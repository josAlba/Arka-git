//! F-39: configuración de git y herramientas externas de diff/merge (dominio puro).
//!
//! - Interpreta `git config --list --show-origin -z` y `git difftool|mergetool --tool-help`.
//! - Decide qué claves son sensibles (se redactan antes de salir hacia la UI) y cuáles son de
//!   solo lectura.
//! - Valida la sintaxis de una clave nueva y calcula valores efectivos y conflictos global/local.
//! - Construye los argumentos de `git difftool` / `git mergetool` (siempre en array).

use arka_contract::{
    ExternalToolDto, GitConfigConflictDto, GitConfigEffectiveDto, GitConfigEntryDto, GitConfigScope,
};

use crate::shared::{AppResult, fail};

/// Texto que sustituye a un valor sensible.
pub const REDACTED: &str = "••••••";

/// F-39.3: atajos con control propio en la UI.
pub const COMMON_KEYS: [&str; 7] = [
    "core.autocrlf",
    "core.editor",
    "core.pager",
    "pull.rebase",
    "fetch.prune",
    "diff.tool",
    "merge.tool",
];

/// Nivel de configuración que lee git.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigLevel {
    System,
    Global,
    Local,
}

impl ConfigLevel {
    /// Opción de `git config` (`--system`, `--global`, `--local`).
    pub fn flag(self) -> &'static str {
        match self {
            Self::System => "--system",
            Self::Global => "--global",
            Self::Local => "--local",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Global => "global",
            Self::Local => "local",
        }
    }
}

impl From<GitConfigScope> for ConfigLevel {
    fn from(scope: GitConfigScope) -> Self {
        match scope {
            GitConfigScope::Global => Self::Global,
            GitConfigScope::Local => Self::Local,
        }
    }
}

/// Entrada cruda de `git config --list --show-origin -z`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawConfigEntry {
    /// Origen sin el prefijo `file:` (`/home/ana/.gitconfig`, `command line:`…).
    pub origin: String,
    pub key: String,
    /// `None` si la clave aparece sin `=` (booleano implícito).
    pub value: Option<String>,
}

/// F-39.1: interpreta `git config --list --show-origin -z`.
///
/// Formato: `origen NUL clave LF valor NUL` por entrada (sin `LF valor` si la clave no lleva
/// valor). Los valores pueden contener saltos de línea: solo el primer LF separa la clave.
pub fn parse_config_list(out: &str) -> Vec<RawConfigEntry> {
    let mut tokens = out.split('\0');
    let mut entries = Vec::new();
    while let Some(origin) = tokens.next() {
        if origin.is_empty() {
            continue;
        }
        let Some(item) = tokens.next() else { break };
        let (key, value) = match item.split_once('\n') {
            Some((k, v)) => (k, Some(v.to_string())),
            None => (item, None),
        };
        if key.is_empty() {
            continue;
        }
        let origin = origin.strip_prefix("file:").unwrap_or(origin);
        entries.push(RawConfigEntry {
            origin: origin.to_string(),
            key: key.to_string(),
            value,
        });
    }
    entries
}

/// Sección y nombre en minúsculas (git no distingue mayúsculas en ellos); la subsección se respeta.
pub fn canonical_key(key: &str) -> String {
    let Some((section, rest)) = key.split_once('.') else {
        return key.to_ascii_lowercase();
    };
    match rest.rsplit_once('.') {
        Some((sub, name)) => format!(
            "{}.{sub}.{}",
            section.to_ascii_lowercase(),
            name.to_ascii_lowercase()
        ),
        None => format!(
            "{}.{}",
            section.to_ascii_lowercase(),
            rest.to_ascii_lowercase()
        ),
    }
}

/// Clave de configuración con la sintaxis de git (`sección[.subsección].nombre`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigKey(String);

impl ConfigKey {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn valid_section(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn valid_name(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// F-39.2: valida una clave antes de escribirla. Devuelve `git-config.invalid-key` si no es
/// `sección.nombre` o `sección.subsección.nombre` (sección alfanumérica o `-`, nombre que empieza
/// por letra, subsección sin saltos de línea ni NUL).
pub fn validate_config_key(key: &str) -> AppResult<ConfigKey> {
    let key = key.trim();
    let invalid = || {
        fail(
            "git-config.invalid-key",
            format!(
                "«{key}» no es una clave válida: usa sección.nombre o sección.subsección.nombre"
            ),
        )
    };
    if key.starts_with('-') || key.contains(['\n', '\r', '\0']) {
        return invalid();
    }
    let Some((section, rest)) = key.split_once('.') else {
        return invalid();
    };
    let (sub, name) = match rest.rsplit_once('.') {
        Some((sub, name)) => (Some(sub), name),
        None => (None, rest),
    };
    if !valid_section(section) || !valid_name(name) || sub.is_some_and(str::is_empty) {
        return invalid();
    }
    Ok(ConfigKey(key.to_string()))
}

/// URL con credenciales (`https://usuario:token@host/…`).
pub fn has_userinfo(text: &str) -> bool {
    text.split("://").skip(1).any(|rest| {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        authority.contains('@')
    })
}

/// Sustituye la parte `usuario[:clave]@` de cada URL por [`REDACTED`].
pub fn redact_userinfo(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("://") {
        out.push_str(&rest[..i + 3]);
        rest = &rest[i + 3..];
        let end = rest.find(['/', '?', '#', ' ']).unwrap_or(rest.len());
        match rest[..end].rfind('@') {
            Some(at) => {
                out.push_str(REDACTED);
                out.push_str(&rest[at..end]);
            }
            None => out.push_str(&rest[..end]),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// F-39.7: la clave guarda secretos (`*token*`, `*password*`, `*secret*`, `credential.*`,
/// `http.*.extraheader`).
pub fn is_sensitive_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    k.contains("token")
        || k.contains("password")
        || k.contains("secret")
        || k.starts_with("credential.")
        || (k.starts_with("http.") && k.ends_with(".extraheader"))
}

/// F-39.7: la entrada se redacta (clave sensible o valor con una URL con credenciales).
pub fn is_sensitive(key: &str, value: &str) -> bool {
    is_sensitive_key(key) || has_userinfo(value)
}

/// F-39.7: `credential.helper` (y `credential.<url>.helper`) se ve pero no se edita desde Arka.
pub fn is_read_only_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    k.starts_with("credential.") && k.ends_with(".helper")
}

/// Valor que puede salir hacia la UI.
pub fn redact_value(key: &str, value: &str) -> String {
    if is_sensitive_key(key) {
        REDACTED.to_string()
    } else if has_userinfo(value) {
        redact_userinfo(value)
    } else {
        value.to_string()
    }
}

/// F-39.1/F-39.7: entradas listas para la UI (redactadas) de un ámbito. Marca como efectiva la
/// última aparición de cada clave salvo que `overridden` diga que otro ámbito la anula.
pub fn build_entries(
    raw: &[RawConfigEntry],
    scope: GitConfigScope,
    overridden: &dyn Fn(&str) -> bool,
) -> Vec<GitConfigEntryDto> {
    raw.iter()
        .enumerate()
        .map(|(i, e)| {
            let value = e.value.clone().unwrap_or_default();
            let canonical = canonical_key(&e.key);
            let last = !raw[i + 1..]
                .iter()
                .any(|later| canonical_key(&later.key) == canonical);
            let key_has_secret = has_userinfo(&e.key);
            GitConfigEntryDto {
                key: if key_has_secret {
                    redact_userinfo(&e.key)
                } else {
                    e.key.clone()
                },
                sensitive: is_sensitive(&e.key, &value) || key_has_secret,
                read_only: is_read_only_key(&e.key) || key_has_secret,
                value: redact_value(&e.key, &value),
                origin: e.origin.clone(),
                scope,
                effective: last && !overridden(&canonical),
            }
        })
        .collect()
}

fn last_values(raw: &[RawConfigEntry]) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    for e in raw {
        let canonical = canonical_key(&e.key);
        let value = e.value.clone().unwrap_or_default();
        match out.iter_mut().find(|(k, _, _)| *k == canonical) {
            Some(slot) => {
                slot.1 = e.key.clone();
                slot.2 = value;
            }
            None => out.push((canonical, e.key.clone(), value)),
        }
    }
    out
}

/// F-39.4: valor efectivo de cada clave (el último que lee git: sistema → global → local),
/// redactado si es sensible y ordenado por clave.
pub fn effective_values(
    system: &[RawConfigEntry],
    global: &[RawConfigEntry],
    local: &[RawConfigEntry],
) -> Vec<GitConfigEffectiveDto> {
    let mut out: Vec<(String, GitConfigEffectiveDto)> = Vec::new();
    for (level, raw) in [
        (ConfigLevel::System, system),
        (ConfigLevel::Global, global),
        (ConfigLevel::Local, local),
    ] {
        for (canonical, key, value) in last_values(raw) {
            let dto = GitConfigEffectiveDto {
                key: if has_userinfo(&key) {
                    redact_userinfo(&key)
                } else {
                    key.clone()
                },
                sensitive: is_sensitive(&key, &value) || has_userinfo(&key),
                value: redact_value(&key, &value),
                scope: level.name().to_string(),
            };
            match out.iter_mut().find(|(k, _)| *k == canonical) {
                Some(slot) => slot.1 = dto,
                None => out.push((canonical, dto)),
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out.into_iter().map(|(_, dto)| dto).collect()
}

/// F-39.4: claves con valores distintos en global y local (gana local). Valores redactados.
pub fn config_conflicts(
    global: &[RawConfigEntry],
    local: &[RawConfigEntry],
) -> Vec<GitConfigConflictDto> {
    let globals = last_values(global);
    let mut out: Vec<GitConfigConflictDto> = last_values(local)
        .into_iter()
        .filter_map(|(canonical, key, local_value)| {
            let (_, _, global_value) = globals.iter().find(|(k, _, _)| *k == canonical)?;
            (*global_value != local_value).then(|| GitConfigConflictDto {
                key: if has_userinfo(&key) {
                    redact_userinfo(&key)
                } else {
                    key.clone()
                },
                global_value: redact_value(&key, global_value),
                local_value: redact_value(&key, &local_value),
            })
        })
        .collect();
    out.sort_by(|a, b| a.key.cmp(&b.key));
    out
}

/// Qué herramienta externa se usa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    Diff,
    Merge,
}

impl ToolKind {
    /// Subcomando de git (`difftool` / `mergetool`).
    pub fn command(self) -> &'static str {
        match self {
            Self::Diff => "difftool",
            Self::Merge => "mergetool",
        }
    }

    /// Clave que guarda la preferida (`diff.tool` / `merge.tool`).
    pub fn config_key(self) -> &'static str {
        match self {
            Self::Diff => "diff.tool",
            Self::Merge => "merge.tool",
        }
    }
}

/// F-39.5: interpreta `git difftool|mergetool --tool-help`.
///
/// Las herramientas son líneas con doble tabulador (`\t\tmeld   Use Meld…`). Las que aparecen
/// antes de «The following tools are valid, but not currently available» están instaladas; las
/// de la subsección `user-defined:` llegan como `nombre.cmd orden` y son del usuario.
pub fn parse_tool_help(out: &str) -> Vec<ExternalToolDto> {
    let mut tools: Vec<ExternalToolDto> = Vec::new();
    let mut available = true;
    let mut user_defined = false;
    for line in out.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("The following tools are valid, but not currently available") {
            available = false;
            user_defined = false;
            continue;
        }
        if trimmed.starts_with("No suitable tool") || trimmed.starts_with("Some of the tools") {
            continue;
        }
        if line.starts_with('\t') && !line.starts_with("\t\t") {
            user_defined = trimmed == "user-defined:";
            continue;
        }
        if !line.starts_with("\t\t") || trimmed.is_empty() {
            continue;
        }
        let (name, description) = match trimmed.split_once(char::is_whitespace) {
            Some((n, d)) => (n, d.trim()),
            None => (trimmed, ""),
        };
        let (name, description) = if user_defined {
            (name.strip_suffix(".cmd").unwrap_or(name), String::new())
        } else {
            (name, description.to_string())
        };
        if name.is_empty() || tools.iter().any(|t| t.name == name) {
            continue;
        }
        tools.push(ExternalToolDto {
            name: name.to_string(),
            description,
            available,
            user_defined,
        });
    }
    tools
}

/// Nombre de herramienta seguro para pasarlo como argumento (`meld`, `bc4`, `vscode`…).
pub fn validate_tool_name(name: &str) -> AppResult<&str> {
    let ok = !name.is_empty()
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok {
        Ok(name)
    } else {
        fail(
            "external-tool.invalid",
            format!("«{name}» no es un nombre de herramienta válido"),
        )
    }
}

/// F-39.6: comprueba que la herramienta elegida se puede lanzar: instalada según `--tool-help`
/// o con una orden propia configurada.
pub fn ensure_tool_available(
    kind: ToolKind,
    tool: Option<&str>,
    detected: &[ExternalToolDto],
    has_custom_cmd: bool,
) -> AppResult<String> {
    let Some(tool) = tool.map(str::trim).filter(|t| !t.is_empty()) else {
        return fail(
            "external-tool.not-configured",
            format!(
                "No hay herramienta externa configurada ({}): elige una en Ajustes → Configuración de git",
                kind.config_key()
            ),
        );
    };
    let tool = validate_tool_name(tool)?;
    match detected.iter().find(|t| t.name == tool) {
        Some(t) if t.available => Ok(tool.to_string()),
        _ if has_custom_cmd => Ok(tool.to_string()),
        Some(_) => fail(
            "external-tool.not-found",
            format!("La herramienta «{tool}» no está instalada o no está en el PATH"),
        ),
        None => fail(
            "external-tool.not-found",
            format!("git no conoce la herramienta «{tool}» y no tiene orden propia configurada"),
        ),
    }
}

/// Ruta de archivo que se puede pasar tras `--`.
pub fn validate_tool_path(path: &str) -> AppResult<&str> {
    if path.trim().is_empty() || path.contains('\0') {
        return fail("external-tool.invalid-path", "Falta el archivo que abrir");
    }
    Ok(path)
}

/// Qué diff se abre en la herramienta externa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffTarget {
    /// Árbol de trabajo frente al índice (`staged = false`) o índice frente a HEAD.
    WorkingTree { staged: bool },
    /// `from..to` de un commit.
    Commit { from: String, to: String },
}

/// F-39.6: `git difftool --no-prompt -t <tool> [--cached | <from> <to>] -- <ruta>`.
pub fn difftool_args(tool: &str, target: &DiffTarget, path: &str) -> Vec<String> {
    let mut args = vec![
        "difftool".to_string(),
        "--no-prompt".into(),
        "-t".into(),
        tool.to_string(),
    ];
    match target {
        DiffTarget::WorkingTree { staged: true } => args.push("--cached".into()),
        DiffTarget::WorkingTree { staged: false } => {}
        DiffTarget::Commit { from, to } => {
            args.push(from.clone());
            args.push(to.clone());
        }
    }
    args.push("--".into());
    args.push(path.to_string());
    args
}

/// F-39.6: `git mergetool --no-prompt -t <tool> -- <ruta>`.
pub fn mergetool_args(tool: &str, path: &str) -> Vec<String> {
    vec![
        "mergetool".to_string(),
        "--no-prompt".into(),
        "-t".into(),
        tool.to_string(),
        "--".into(),
        path.to_string(),
    ]
}

/// Revisión válida para `git difftool` (hash o referencia, nunca una opción).
pub fn validate_revision(rev: &str) -> AppResult<&str> {
    let rev = rev.trim();
    if rev.is_empty() || rev.starts_with('-') || rev.contains(char::is_whitespace) {
        return fail(
            "external-tool.invalid-revision",
            format!("«{rev}» no es una revisión válida"),
        );
    }
    Ok(rev)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(origin: &str, key: &str, value: Option<&str>) -> RawConfigEntry {
        RawConfigEntry {
            origin: origin.into(),
            key: key.into(),
            value: value.map(str::to_string),
        }
    }

    #[test]
    fn f_39_parsea_config_list_con_show_origin_z() {
        let out = "file:/home/ana/.gitconfig\0user.name\nAna García\0\
                   file:/home/ana/.gitconfig\0core.bare\0\
                   file:/home/ana/.gitconfig\0alias.lg\nlog --graph\n--oneline\0\
                   command line:\0color.ui\nfalse\0";
        let entries = parse_config_list(out);
        assert_eq!(
            entries,
            vec![
                raw("/home/ana/.gitconfig", "user.name", Some("Ana García")),
                raw("/home/ana/.gitconfig", "core.bare", None),
                raw(
                    "/home/ana/.gitconfig",
                    "alias.lg",
                    Some("log --graph\n--oneline")
                ),
                raw("command line:", "color.ui", Some("false")),
            ]
        );
    }

    #[test]
    fn f_39_parsea_salida_vacia_o_truncada() {
        assert!(parse_config_list("").is_empty());
        assert!(parse_config_list("file:/x\0").is_empty());
        assert_eq!(
            parse_config_list("file:/x\0a.b\nc").len(),
            1,
            "sin NUL final también se acepta"
        );
    }

    #[test]
    fn f_39_valida_la_sintaxis_de_la_clave() {
        for ok in [
            "pull.rebase",
            "core.autocrlf",
            "remote.origin.url",
            "url.https://github.com/.insteadOf",
            "branch.feature/x.remote",
            "my-tool.cmd-2",
        ] {
            assert!(validate_config_key(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "pull",
            ".rebase",
            "pull.",
            "pull.1rebase",
            "pu ll.rebase",
            "core.auto_crlf",
            "-c.x",
            "a..b",
            "a.b\nc.d",
        ] {
            let err = validate_config_key(bad).unwrap_err();
            assert_eq!(err.code, "git-config.invalid-key", "{bad}");
        }
    }

    #[test]
    fn f_39_detecta_claves_y_valores_sensibles() {
        for key in [
            "github.token",
            "gitlab.accessToken",
            "smtp.password",
            "sendemail.smtpPass.secret",
            "credential.helper",
            "credential.https://github.com.username",
            "http.extraheader",
            "http.https://ejemplo.com/.extraHeader",
        ] {
            assert!(is_sensitive_key(key), "{key}");
        }
        for key in ["user.name", "pull.rebase", "http.sslVerify", "core.editor"] {
            assert!(!is_sensitive_key(key), "{key}");
        }
        assert!(is_sensitive(
            "remote.origin.url",
            "https://ana:ghp_x@github.com/a/b.git"
        ));
        assert!(!is_sensitive(
            "remote.origin.url",
            "git@github.com:ana/b.git"
        ));
        assert!(!is_sensitive("remote.origin.url", "https://github.com/a/b"));
    }

    #[test]
    fn f_39_redacta_sin_dejar_el_secreto_en_claro() {
        assert_eq!(redact_value("github.token", "ghp_123"), REDACTED);
        let url = redact_value(
            "remote.origin.url",
            "https://ana:ghp_123@github.com/a/b.git",
        );
        assert_eq!(url, format!("https://{REDACTED}@github.com/a/b.git"));
        assert!(!url.contains("ghp_123") && !url.contains("ana"));
        assert_eq!(redact_value("user.name", "Ana"), "Ana");
        assert_eq!(
            redact_userinfo("a https://x@h/p y https://h2/q"),
            format!("a https://{REDACTED}@h/p y https://h2/q")
        );
    }

    #[test]
    fn f_39_credential_helper_es_de_solo_lectura() {
        assert!(is_read_only_key("credential.helper"));
        assert!(is_read_only_key("credential.https://github.com.helper"));
        assert!(!is_read_only_key("credential.username"));
        assert!(!is_read_only_key("core.editor"));
    }

    #[test]
    fn f_39_entradas_redactadas_y_efectivas() {
        let raw = vec![
            raw("/g", "core.editor", Some("vim")),
            raw("/g", "github.token", Some("ghp_123")),
            raw("/g", "credential.helper", Some("store")),
            raw("/g", "url.https://ana:tok@h/.insteadof", Some("https://h/")),
            raw("/g", "Core.Editor", Some("nano")),
            raw("/g", "pull.rebase", Some("true")),
        ];
        let entries = build_entries(&raw, GitConfigScope::Global, &|k| k == "pull.rebase");
        assert!(!entries[0].effective, "la segunda aparición gana");
        assert!(entries[4].effective);
        assert!(entries[1].sensitive && entries[1].value == REDACTED);
        assert!(!entries[1].read_only);
        assert!(entries[2].read_only && entries[2].sensitive);
        assert!(entries[3].read_only && !entries[3].key.contains("tok"));
        assert!(!entries[5].effective, "local la anula");
        let json = serde_json::to_string(&entries).unwrap();
        assert!(!json.contains("ghp_123") && !json.contains("ana:tok"));
    }

    #[test]
    fn f_39_valores_efectivos_y_conflictos() {
        let system = vec![raw("/etc/gitconfig", "core.pager", Some("less"))];
        let global = vec![
            raw("/g", "pull.rebase", Some("false")),
            raw("/g", "user.email", Some("ana@a.com")),
            raw("/g", "github.token", Some("ghp_global")),
        ];
        let local = vec![
            raw("/l", "pull.rebase", Some("true")),
            raw("/l", "user.email", Some("ana@a.com")),
            raw("/l", "github.token", Some("ghp_local")),
        ];
        let effective = effective_values(&system, &global, &local);
        let get = |k: &str| effective.iter().find(|e| e.key == k).unwrap();
        assert_eq!(get("core.pager").scope, "system");
        assert_eq!(get("pull.rebase").value, "true");
        assert_eq!(get("pull.rebase").scope, "local");
        assert_eq!(get("github.token").value, REDACTED);
        let conflicts = config_conflicts(&global, &local);
        assert_eq!(conflicts.len(), 2);
        assert_eq!(conflicts[1].key, "pull.rebase");
        assert_eq!(conflicts[1].global_value, "false");
        assert_eq!(conflicts[1].local_value, "true");
        assert_eq!(conflicts[0].global_value, REDACTED);
        let json = serde_json::to_string(&conflicts).unwrap();
        assert!(!json.contains("ghp_"));
    }

    #[test]
    fn f_39_conflictos_ignoran_mayusculas_de_seccion() {
        let global = vec![raw("/g", "Pull.Rebase", Some("false"))];
        let local = vec![raw("/l", "pull.rebase", Some("true"))];
        assert_eq!(config_conflicts(&global, &local).len(), 1);
        assert_eq!(canonical_key("Branch.Main.Remote"), "branch.Main.remote");
    }

    const TOOL_HELP: &str = "'git difftool --tool=<tool>' may be set to one of the following:\n\
\t\tmeld             Use Meld (requires a graphical session)\n\
\t\tvimdiff          Use Vim\n\
\tuser-defined:\n\
\t\tmitool.cmd mitool \"$LOCAL\" \"$REMOTE\"\n\
\n\
The following tools are valid, but not currently available:\n\
\t\tbc               Use Beyond Compare (requires a graphical session)\n\
\t\tkdiff3           Use KDiff3 (requires a graphical session)\n\
\n\
Some of the tools listed above only work in a windowed\n\
environment. If run in a terminal-only session, they will fail.\n";

    #[test]
    fn f_39_parsea_tool_help() {
        let tools = parse_tool_help(TOOL_HELP);
        let names: Vec<_> = tools.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["meld", "vimdiff", "mitool", "bc", "kdiff3"]);
        assert!(tools[0].available && !tools[0].user_defined);
        assert_eq!(
            tools[0].description,
            "Use Meld (requires a graphical session)"
        );
        assert!(tools[2].available && tools[2].user_defined);
        assert!(!tools[3].available);
    }

    #[test]
    fn f_39_parsea_tool_help_sin_herramientas_instaladas() {
        let out = "No suitable tool for 'git mergetool --tool=<tool>' found.\n\n\
The following tools are valid, but not currently available:\n\
\t\tmeld             Use Meld (requires a graphical session)\n";
        let tools = parse_tool_help(out);
        assert_eq!(tools.len(), 1);
        assert!(!tools[0].available);
        assert!(parse_tool_help("").is_empty());
    }

    #[test]
    fn f_39_herramienta_disponible_o_fallback() {
        let tools = parse_tool_help(TOOL_HELP);
        assert_eq!(
            ensure_tool_available(ToolKind::Diff, Some("meld"), &tools, false).unwrap(),
            "meld"
        );
        let none = ensure_tool_available(ToolKind::Diff, None, &tools, false).unwrap_err();
        assert_eq!(none.code, "external-tool.not-configured");
        assert!(none.message.contains("diff.tool"));
        let missing =
            ensure_tool_available(ToolKind::Merge, Some("bc"), &tools, false).unwrap_err();
        assert_eq!(missing.code, "external-tool.not-found");
        let unknown = ensure_tool_available(ToolKind::Diff, Some("rara"), &tools, false);
        assert_eq!(unknown.unwrap_err().code, "external-tool.not-found");
        assert!(ensure_tool_available(ToolKind::Diff, Some("rara"), &tools, true).is_ok());
        let bad = ensure_tool_available(ToolKind::Diff, Some("--extcmd=rm"), &tools, true);
        assert_eq!(bad.unwrap_err().code, "external-tool.invalid");
    }

    #[test]
    fn f_39_argumentos_de_difftool_y_mergetool_en_array() {
        assert_eq!(
            difftool_args(
                "meld",
                &DiffTarget::WorkingTree { staged: false },
                "src/a b.rs"
            ),
            ["difftool", "--no-prompt", "-t", "meld", "--", "src/a b.rs"]
        );
        assert_eq!(
            difftool_args("meld", &DiffTarget::WorkingTree { staged: true }, "a"),
            [
                "difftool",
                "--no-prompt",
                "-t",
                "meld",
                "--cached",
                "--",
                "a"
            ]
        );
        assert_eq!(
            difftool_args(
                "bc",
                &DiffTarget::Commit {
                    from: "abc^".into(),
                    to: "abc".into()
                },
                "-raro"
            ),
            [
                "difftool",
                "--no-prompt",
                "-t",
                "bc",
                "abc^",
                "abc",
                "--",
                "-raro"
            ]
        );
        assert_eq!(
            mergetool_args("kdiff3", "x.txt"),
            ["mergetool", "--no-prompt", "-t", "kdiff3", "--", "x.txt"]
        );
    }

    #[test]
    fn f_39_valida_revision_y_ruta() {
        assert!(validate_revision("abc123").is_ok());
        assert!(validate_revision("--output=x").is_err());
        assert!(validate_revision("a b").is_err());
        assert!(validate_tool_path("").is_err());
        assert!(validate_tool_path("a.rs").is_ok());
    }
}
