//! F-32: claves SSH del usuario (`~/.ssh`).
//!
//! Value objects que validan todo lo que acaba en la línea de órdenes de `ssh-keygen`, `ssh-add` o
//! `ssh`, e interpretación pura de la salida de `ssh -T git@<forja>`. La passphrase nunca aparece
//! en `Debug` ni en los mensajes de error.

use arka_contract::{
    ForgeKind, GenerateSshKey, SshKeyDto, SshKeyTestDto, SshKeyTestStatus, SshKeyTypeDto,
};

use crate::shared::{AppResult, fail};

pub const MAX_KEY_NAME_LEN: usize = 64;
pub const MAX_COMMENT_LEN: usize = 256;
/// `ssh-keygen` rechaza passphrases de 4 caracteres o menos.
pub const MIN_PASSPHRASE_LEN: usize = 5;
const MAX_PASSPHRASE_LEN: usize = 1024;
pub const MAX_TITLE_LEN: usize = 100;
/// Bits de las claves RSA que genera Arka.
pub const RSA_BITS: u32 = 4096;

/// Nombre de archivo de una clave dentro de `~/.ssh` (sin `.pub`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyName(String);

impl KeyName {
    /// Un solo segmento `[A-Za-z0-9._@-]`, sin `-` ni `.` inicial (ni opciones ni archivos ocultos)
    /// y sin acabar en `.pub`.
    pub fn parse(raw: &str) -> AppResult<Self> {
        let name = raw.trim();
        let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@');
        let valid = !name.is_empty()
            && name.len() <= MAX_KEY_NAME_LEN
            && name.chars().all(allowed)
            && !name.starts_with(['-', '.'])
            && !name.contains("..")
            && !name.ends_with(".pub");
        if !valid {
            return fail(
                "ssh-key.invalid-name",
                "Nombre de clave no válido: usa letras, números, «.», «_», «-» o «@», sin carpetas ni «.pub»",
            );
        }
        Ok(Self(name.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// `<nombre>.pub`.
    pub fn public_file(&self) -> String {
        format!("{}.pub", self.0)
    }
}

/// Passphrase opcional de una clave nueva. Solo se expone para pasarla al proceso.
#[derive(Clone, PartialEq, Eq)]
pub struct Passphrase(String);

impl std::fmt::Debug for Passphrase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Passphrase(***)")
    }
}

impl Passphrase {
    /// Vacía (sin passphrase) o de al menos [`MIN_PASSPHRASE_LEN`] caracteres, sin controles.
    pub fn parse(raw: &str) -> AppResult<Self> {
        if raw.is_empty() {
            return Ok(Self(String::new()));
        }
        let len = raw.chars().count();
        if !(MIN_PASSPHRASE_LEN..=MAX_PASSPHRASE_LEN).contains(&len)
            || raw.chars().any(char::is_control)
        {
            return fail(
                "ssh-key.invalid-passphrase",
                format!(
                    "La passphrase debe tener al menos {MIN_PASSPHRASE_LEN} caracteres y no puede contener saltos de línea"
                ),
            );
        }
        Ok(Self(raw.to_string()))
    }

    /// F-32.6: passphrase de una clave que ya existe (para `ssh-add`). Puede ser corta, pero no
    /// lleva controles: viaja como una línea al ayudante `SSH_ASKPASS`.
    pub fn existing(raw: &str) -> AppResult<Self> {
        if raw.chars().count() > MAX_PASSPHRASE_LEN || raw.chars().any(char::is_control) {
            return fail(
                "ssh-key.invalid-passphrase",
                "La passphrase no puede contener saltos de línea ni caracteres de control",
            );
        }
        Ok(Self(raw.to_string()))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Texto en claro: solo para el entorno del ayudante `SSH_ASKPASS` (nunca para argumentos).
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Sustituye la passphrase por `***` en un texto (mensajes de error de terceros).
    pub fn redact(&self, text: &str) -> String {
        if self.0.is_empty() {
            text.to_string()
        } else {
            text.replace(&self.0, "***")
        }
    }
}

/// Comentario de la clave (normalmente el email).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyComment(String);

impl KeyComment {
    pub fn parse(raw: &str) -> AppResult<Self> {
        let comment = raw.trim();
        if comment.chars().count() > MAX_COMMENT_LEN || comment.chars().any(char::is_control) {
            return fail(
                "ssh-key.invalid-comment",
                format!(
                    "El comentario no puede tener saltos de línea ni más de {MAX_COMMENT_LEN} caracteres"
                ),
            );
        }
        Ok(Self(comment.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// F-32.2: clave a generar, ya validada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSshKey {
    pub key_type: SshKeyTypeDto,
    pub name: KeyName,
    pub comment: KeyComment,
    pub passphrase: Passphrase,
}

impl NewSshKey {
    pub fn from_message(msg: &GenerateSshKey) -> AppResult<Self> {
        Ok(Self {
            key_type: msg.key_type,
            name: KeyName::parse(&msg.name)?,
            comment: KeyComment::parse(&msg.comment)?,
            passphrase: Passphrase::parse(&msg.passphrase)?,
        })
    }

    /// F-32.5: con passphrase, `ssh-keygen` la pide a `SSH_ASKPASS` en lugar de recibirla con `-N`.
    pub fn needs_askpass(&self) -> bool {
        !self.passphrase.is_empty()
    }

    /// Argumentos de `ssh-keygen` (en array, sin shell) para crear la clave en `private_path`.
    /// La passphrase nunca va aquí (F-32.5): `/proc/<pid>/cmdline` es legible por cualquier
    /// usuario local. Sin passphrase se pasa `-N ""` para que no pregunte nada.
    pub fn keygen_args(&self, private_path: &str) -> Vec<String> {
        let mut args: Vec<String> = vec!["-q".into(), "-t".into()];
        match self.key_type {
            SshKeyTypeDto::Ed25519 => args.push("ed25519".into()),
            SshKeyTypeDto::Rsa => {
                args.extend(["rsa".into(), "-b".into(), RSA_BITS.to_string()]);
            }
        }
        args.extend(["-C".into(), self.comment.as_str().into()]);
        if !self.needs_askpass() {
            args.extend(["-N".into(), String::new()]);
        }
        args.extend(["-f".into(), private_path.into()]);
        args
    }
}

/// F-32.7: clave a importar, ya validada. `source` es la privada; su `.pub` va al lado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportPlan {
    pub source: String,
    pub name: KeyName,
}

fn is_absolute_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    path.starts_with('/')
        || path.starts_with("\\\\")
        || (bytes.len() > 2
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'\\' | b'/'))
}

impl ImportPlan {
    /// Ruta absoluta de la privada (o de su `.pub`) y nombre en `~/.ssh`; si no se indica nombre,
    /// el del archivo.
    pub fn parse(path: &str, name: &str) -> AppResult<Self> {
        let path = path.trim();
        if path.is_empty() || !is_absolute_path(path) || path.chars().any(char::is_control) {
            return fail(
                "ssh-key.import-path",
                "Indica la ruta absoluta de la clave privada que quieres importar",
            );
        }
        let source = path.strip_suffix(".pub").unwrap_or(path).to_string();
        let file_name = source
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default()
            .to_string();
        let name = if name.trim().is_empty() {
            file_name.as_str()
        } else {
            name
        };
        Ok(Self {
            name: KeyName::parse(name)?,
            source,
        })
    }
}

/// F-32.8: el borrado solo sigue si se ha escrito el nombre exacto de la clave.
pub fn confirm_deletion(name: &KeyName, typed: &str) -> AppResult<()> {
    if typed.trim() != name.as_str() {
        return fail(
            "ssh-key.confirmation-mismatch",
            format!("Escribe «{}» para confirmar el borrado", name.as_str()),
        );
    }
    Ok(())
}

/// Título con el que se sube la clave a GitHub.
pub fn validate_title(raw: &str) -> AppResult<String> {
    let title = raw.trim();
    if title.is_empty()
        || title.chars().count() > MAX_TITLE_LEN
        || title.chars().any(char::is_control)
    {
        return fail(
            "ssh-key.invalid-title",
            format!(
                "El título es obligatorio, de una línea y de como mucho {MAX_TITLE_LEN} caracteres"
            ),
        );
    }
    Ok(title.to_string())
}

fn default_key_name(key_type: SshKeyTypeDto) -> &'static str {
    match key_type {
        SshKeyTypeDto::Ed25519 => "id_ed25519",
        SshKeyTypeDto::Rsa => "id_rsa",
    }
}

/// Nombre libre para una clave nueva del tipo dado (`id_ed25519`, `id_ed25519_2`…).
pub fn suggest_key_name(key_type: SshKeyTypeDto, taken: &[String]) -> String {
    let base = default_key_name(key_type);
    let free = |n: &String| !taken.contains(n);
    std::iter::once(base.to_string())
        .chain((2..).map(|i| format!("{base}_{i}")))
        .find(free)
        .unwrap_or_else(|| base.to_string())
}

/// Host SSH de la forja pública.
pub fn forge_ssh_host(forge: ForgeKind) -> &'static str {
    match forge {
        ForgeKind::Github => "github.com",
        ForgeKind::Gitlab => "gitlab.com",
        ForgeKind::Bitbucket => "bitbucket.org",
    }
}

/// Tipo legible a partir del algoritmo de OpenSSH.
fn key_type_label(algorithm: &str) -> Option<&'static str> {
    Some(match algorithm {
        "ssh-ed25519" => "ED25519",
        "sk-ssh-ed25519@openssh.com" => "ED25519-SK",
        "ssh-rsa" => "RSA",
        "ssh-dss" => "DSA",
        a if a.starts_with("ecdsa-sha2-") => "ECDSA",
        a if a.starts_with("sk-ecdsa-sha2-") => "ECDSA-SK",
        _ => return None,
    })
}

/// Tipo y comentario a partir de la línea de una clave pública (`ssh-ed25519 AAAA… comentario`).
pub fn describe_public_key(line: &str) -> Option<(String, String)> {
    let mut parts = line.trim().splitn(3, char::is_whitespace);
    let key_type = key_type_label(parts.next()?)?;
    parts.next().filter(|blob| !blob.is_empty())?;
    let comment = parts.next().unwrap_or_default().trim().to_string();
    Some((key_type.to_string(), comment))
}

/// Marca como cargadas las claves cuya huella está en el agente.
pub fn mark_loaded(keys: &mut [SshKeyDto], agent_fingerprints: &[String]) {
    for key in keys {
        key.loaded = key
            .fingerprint
            .as_ref()
            .is_some_and(|fp| agent_fingerprints.contains(fp));
    }
}

/// Salida de `ssh -T git@<host>`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SshTestOutput {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

/// Saludos de las forjas cuando reconocen la clave.
const GREETINGS: [&str; 4] = [
    "successfully authenticated",
    "welcome to gitlab",
    "authenticated via",
    "logged in as",
];

/// Usuario del saludo: `Hi ana!` (GitHub), `Welcome to GitLab, @ana!`, `logged in as ana.`.
fn greeting_user(line: &str) -> Option<String> {
    let user = if let Some(rest) = line.strip_prefix("Hi ") {
        rest.split('!').next()
    } else if let Some((_, rest)) = line.split_once(", @") {
        rest.split('!').next()
    } else if let Some((_, rest)) = line.split_once("logged in as ") {
        rest.split_whitespace()
            .next()
            .map(|u| u.trim_end_matches('.'))
    } else {
        None
    };
    user.map(str::trim)
        .filter(|u| !u.is_empty() && !u.contains(char::is_whitespace))
        .map(str::to_string)
}

/// F-32.3: interpreta la prueba de conexión.
pub fn interpret_ssh_test(host: &str, out: &SshTestOutput) -> SshKeyTestDto {
    let combined = format!("{}\n{}", out.stdout, out.stderr);
    // `accept-new` añade el host a known_hosts y lo avisa: no es parte del resultado.
    let lines: Vec<&str> = combined
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("Warning: Permanently added"))
        .collect();
    let lower = combined.to_lowercase();
    let has = |n: &str| lower.contains(n);
    let result = |status, user, message: &str| SshKeyTestDto {
        host: host.to_string(),
        status,
        user,
        message: message.to_string(),
    };
    let last = lines.last().copied().unwrap_or_default();
    if out.timed_out {
        return result(SshKeyTestStatus::TimedOut, None, last);
    }
    if let Some(greeting) = lines.iter().find(|l| {
        let l = l.to_lowercase();
        GREETINGS.iter().any(|g| l.contains(g))
    }) {
        let user = lines.iter().find_map(|l| greeting_user(l));
        return result(SshKeyTestStatus::Authenticated, user, greeting);
    }
    let status =
        if has("remote host identification has changed") || has("host key verification failed") {
            SshKeyTestStatus::HostKeyChanged
        } else if has("permission denied") || has("too many authentication failures") {
            SshKeyTestStatus::Denied
        } else if has("could not resolve hostname")
            || has("name or service not known")
            || has("connection refused")
            || has("timed out")
            || has("no route to host")
            || has("network is unreachable")
        {
            SshKeyTestStatus::Unreachable
        } else {
            SshKeyTestStatus::Failed
        };
    let message = match status {
        SshKeyTestStatus::HostKeyChanged => lines
            .iter()
            .find(|l| l.to_lowercase().contains("host key verification failed"))
            .copied()
            .unwrap_or(last),
        _ => last,
    };
    result(status, None, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn generate(name: &str, comment: &str, passphrase: &str) -> GenerateSshKey {
        GenerateSshKey {
            key_type: SshKeyTypeDto::Ed25519,
            name: name.into(),
            comment: comment.into(),
            passphrase: passphrase.into(),
        }
    }

    #[test]
    fn f_32_2_nombre_de_clave_valido() {
        for ok in ["id_ed25519", "github-ana", "trabajo.2026", "ana@portatil"] {
            assert_eq!(KeyName::parse(ok).unwrap().as_str(), ok);
        }
        assert_eq!(
            KeyName::parse("  id_rsa ").unwrap().public_file(),
            "id_rsa.pub"
        );
    }

    #[test]
    fn f_32_2_nombre_de_clave_no_puede_escapar_de_ssh_ni_inyectar_opciones() {
        for bad in [
            "",
            "   ",
            "../id_rsa",
            "sub/id",
            "sub\\id",
            "-oProxyCommand=x",
            ".hidden",
            "con espacio",
            "id_ed25519.pub",
            "a\nb",
            "ñandú",
            &"a".repeat(MAX_KEY_NAME_LEN + 1),
        ] {
            let e = KeyName::parse(bad).unwrap_err();
            assert_eq!(e.code, "ssh-key.invalid-name", "{bad:?}");
        }
    }

    #[test]
    fn f_32_2_passphrase_vacia_o_de_al_menos_cinco_caracteres() {
        assert!(Passphrase::parse("").unwrap().is_empty());
        assert_eq!(Passphrase::parse("cinco").unwrap().expose(), "cinco");
        for bad in ["1234", "linea\nnueva", "nul\0x"] {
            let e = Passphrase::parse(bad).unwrap_err();
            assert_eq!(e.code, "ssh-key.invalid-passphrase");
            assert!(!e.message.contains(bad));
        }
    }

    #[test]
    fn f_32_2_la_passphrase_nunca_aparece_en_debug_ni_en_errores() {
        let key = NewSshKey::from_message(&generate("id", "ana@ejemplo.com", "s3creta!")).unwrap();
        assert!(!format!("{key:?}").contains("s3creta!"));
        assert_eq!(
            key.passphrase.redact("falló con s3creta! en la entrada"),
            "falló con *** en la entrada"
        );
        let empty = Passphrase::parse("").unwrap();
        assert_eq!(empty.redact("sin cambios"), "sin cambios");
    }

    #[test]
    fn f_32_2_comentario_sin_saltos_de_linea() {
        assert_eq!(
            KeyComment::parse(" ana@ejemplo.com ").unwrap().as_str(),
            "ana@ejemplo.com"
        );
        assert_eq!(KeyComment::parse("").unwrap().as_str(), "");
        assert_eq!(
            KeyComment::parse("a\nb").unwrap_err().code,
            "ssh-key.invalid-comment"
        );
        assert_eq!(
            KeyComment::parse(&"x".repeat(MAX_COMMENT_LEN + 1))
                .unwrap_err()
                .code,
            "ssh-key.invalid-comment"
        );
    }

    #[test]
    fn f_32_2_argumentos_de_ssh_keygen_para_ed25519_y_rsa() {
        let key = NewSshKey::from_message(&generate("id_ed25519", "ana@ejemplo.com", "")).unwrap();
        assert_eq!(
            key.keygen_args("/home/ana/.ssh/id_ed25519"),
            [
                "-q",
                "-t",
                "ed25519",
                "-C",
                "ana@ejemplo.com",
                "-N",
                "",
                "-f",
                "/home/ana/.ssh/id_ed25519"
            ]
        );
        let mut rsa = generate("id_rsa", "", "frase-larga");
        rsa.key_type = SshKeyTypeDto::Rsa;
        let args = NewSshKey::from_message(&rsa)
            .unwrap()
            .keygen_args("/k/id_rsa");
        assert_eq!(
            args,
            ["-q", "-t", "rsa", "-b", "4096", "-C", "", "-f", "/k/id_rsa"]
        );
    }

    #[test]
    fn f_32_5_la_passphrase_nunca_va_en_los_argumentos_de_ssh_keygen() {
        let key =
            NewSshKey::from_message(&generate("id", "ana@ejemplo.com", "frase-secreta")).unwrap();
        let args = key.keygen_args("/home/ana/.ssh/id");
        assert!(key.needs_askpass());
        assert!(
            !args.iter().any(|a| a.contains("frase-secreta")),
            "{args:?}"
        );
        assert!(
            !args.contains(&"-N".to_string()),
            "sin -N: la pide SSH_ASKPASS"
        );
        let plain = NewSshKey::from_message(&generate("id", "", "")).unwrap();
        assert!(!plain.needs_askpass());
    }

    #[test]
    fn f_32_6_passphrase_de_una_clave_existente() {
        assert!(Passphrase::existing("").unwrap().is_empty());
        // Las claves antiguas pueden tener passphrases cortas: solo se rechazan los controles.
        assert_eq!(Passphrase::existing("abc").unwrap().expose(), "abc");
        for bad in ["con\nsalto", "nul\0x"] {
            let e = Passphrase::existing(bad).unwrap_err();
            assert_eq!(e.code, "ssh-key.invalid-passphrase");
            assert!(!e.message.contains(bad));
        }
        assert!(Passphrase::existing(&"x".repeat(2000)).is_err());
    }

    #[test]
    fn f_32_7_importar_valida_la_ruta_y_deduce_el_nombre() {
        let plan = ImportPlan::parse("/home/ana/Descargas/trabajo", "").unwrap();
        assert_eq!(plan.source, "/home/ana/Descargas/trabajo");
        assert_eq!(plan.name.as_str(), "trabajo");
        // Si se elige la `.pub`, se importa la pareja.
        let from_pub = ImportPlan::parse("  /tmp/claves/id_ed25519.pub ", "").unwrap();
        assert_eq!(from_pub.source, "/tmp/claves/id_ed25519");
        assert_eq!(from_pub.name.as_str(), "id_ed25519");
        let renamed = ImportPlan::parse("C:\\Users\\ana\\id_rsa", "servidor").unwrap();
        assert_eq!(renamed.source, "C:\\Users\\ana\\id_rsa");
        assert_eq!(renamed.name.as_str(), "servidor");
        for (bad, code) in [
            ("", "ssh-key.import-path"),
            ("relativa/id", "ssh-key.import-path"),
            ("/a/b\nc", "ssh-key.import-path"),
            ("/home/ana/.oculta", "ssh-key.invalid-name"),
        ] {
            assert_eq!(
                ImportPlan::parse(bad, "").unwrap_err().code,
                code,
                "{bad:?}"
            );
        }
        assert_eq!(
            ImportPlan::parse("/tmp/id", "../fuera").unwrap_err().code,
            "ssh-key.invalid-name"
        );
    }

    #[test]
    fn f_32_8_borrar_exige_escribir_el_nombre_exacto() {
        let name = KeyName::parse("trabajo").unwrap();
        assert!(confirm_deletion(&name, "trabajo").is_ok());
        assert!(confirm_deletion(&name, " trabajo ").is_ok());
        for typed in ["", "Trabajo", "trabajo.pub", "otra"] {
            assert_eq!(
                confirm_deletion(&name, typed).unwrap_err().code,
                "ssh-key.confirmation-mismatch",
                "{typed:?}"
            );
        }
    }

    #[test]
    fn f_32_2_un_mensaje_no_valido_no_construye_la_clave() {
        assert_eq!(
            NewSshKey::from_message(&generate("../x", "", ""))
                .unwrap_err()
                .code,
            "ssh-key.invalid-name"
        );
        assert_eq!(
            NewSshKey::from_message(&generate("id", "", "123"))
                .unwrap_err()
                .code,
            "ssh-key.invalid-passphrase"
        );
    }

    #[test]
    fn f_32_2_sugiere_un_nombre_que_no_existe() {
        assert_eq!(suggest_key_name(SshKeyTypeDto::Ed25519, &[]), "id_ed25519");
        let taken = vec!["id_ed25519".to_string(), "id_ed25519_2".to_string()];
        assert_eq!(
            suggest_key_name(SshKeyTypeDto::Ed25519, &taken),
            "id_ed25519_3"
        );
        assert_eq!(suggest_key_name(SshKeyTypeDto::Rsa, &taken), "id_rsa");
    }

    #[test]
    fn f_32_3_hosts_de_las_forjas() {
        assert_eq!(forge_ssh_host(ForgeKind::Github), "github.com");
        assert_eq!(forge_ssh_host(ForgeKind::Gitlab), "gitlab.com");
        assert_eq!(forge_ssh_host(ForgeKind::Bitbucket), "bitbucket.org");
    }

    #[test]
    fn f_32_3_titulo_para_github() {
        assert_eq!(validate_title("  Portátil  ").unwrap(), "Portátil");
        for bad in ["", "  ", "a\nb", &"t".repeat(MAX_TITLE_LEN + 1)] {
            assert_eq!(
                validate_title(bad).unwrap_err().code,
                "ssh-key.invalid-title"
            );
        }
    }

    #[test]
    fn f_32_1_describe_la_linea_de_una_clave_publica() {
        assert_eq!(
            describe_public_key("ssh-ed25519 AAAAC3Nz ana@ejemplo.com portátil\n"),
            Some(("ED25519".into(), "ana@ejemplo.com portátil".into()))
        );
        assert_eq!(
            describe_public_key("ssh-rsa AAAAB3Nz"),
            Some(("RSA".into(), String::new()))
        );
        assert_eq!(
            describe_public_key("ecdsa-sha2-nistp256 AAAAE2 x"),
            Some(("ECDSA".into(), "x".into()))
        );
        assert_eq!(
            describe_public_key("sk-ssh-ed25519@openssh.com AAAA y"),
            Some(("ED25519-SK".into(), "y".into()))
        );
        assert_eq!(describe_public_key("basura"), None);
        assert_eq!(describe_public_key(""), None);
    }

    #[test]
    fn f_32_1_marca_las_claves_cargadas_en_el_agente() {
        let key = |fp: Option<&str>| SshKeyDto {
            fingerprint: fp.map(str::to_string),
            ..SshKeyDto::default()
        };
        let mut keys = vec![key(Some("SHA256:a")), key(Some("SHA256:b")), key(None)];
        mark_loaded(&mut keys, &["SHA256:b".to_string()]);
        assert_eq!(
            keys.iter().map(|k| k.loaded).collect::<Vec<_>>(),
            [false, true, false]
        );
    }

    fn out(code: i32, stdout: &str, stderr: &str) -> SshTestOutput {
        SshTestOutput {
            code,
            stdout: stdout.into(),
            stderr: stderr.into(),
            timed_out: false,
        }
    }

    #[test]
    fn f_32_3_github_autenticado_aunque_ssh_salga_con_codigo_1() {
        let r = interpret_ssh_test(
            "github.com",
            &out(
                1,
                "",
                "Warning: Permanently added 'github.com' (ED25519) to the list of known hosts.\r\nHi ana-dev! You've successfully authenticated, but GitHub does not provide shell access.\n",
            ),
        );
        assert_eq!(r.status, SshKeyTestStatus::Authenticated);
        assert_eq!(r.user.as_deref(), Some("ana-dev"));
        assert_eq!(r.host, "github.com");
        assert!(r.message.starts_with("Hi ana-dev!"));
    }

    #[test]
    fn f_32_3_gitlab_y_bitbucket_autenticados() {
        let gl = interpret_ssh_test("gitlab.com", &out(0, "Welcome to GitLab, @ana!\n", ""));
        assert_eq!(gl.status, SshKeyTestStatus::Authenticated);
        assert_eq!(gl.user.as_deref(), Some("ana"));
        let bb_old = interpret_ssh_test(
            "bitbucket.org",
            &out(
                0,
                "logged in as ana.\n\nYou can use git to connect to Bitbucket. Shell access is disabled\n",
                "",
            ),
        );
        assert_eq!(bb_old.status, SshKeyTestStatus::Authenticated);
        assert_eq!(bb_old.user.as_deref(), Some("ana"));
        let bb = interpret_ssh_test(
            "bitbucket.org",
            &out(
                0,
                "authenticated via ssh key.\n\nYou can use git to connect to Bitbucket. Shell access is disabled\n",
                "",
            ),
        );
        assert_eq!(bb.status, SshKeyTestStatus::Authenticated);
        assert_eq!(bb.user, None);
    }

    #[test]
    fn f_32_3_clave_rechazada_host_cambiado_e_inalcanzable() {
        let denied = interpret_ssh_test(
            "github.com",
            &out(255, "", "git@github.com: Permission denied (publickey).\n"),
        );
        assert_eq!(denied.status, SshKeyTestStatus::Denied);
        assert_eq!(
            denied.message,
            "git@github.com: Permission denied (publickey)."
        );
        let changed = interpret_ssh_test(
            "github.com",
            &out(
                255,
                "",
                "@@@@@@@\n@    WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!     @\nHost key verification failed.\n",
            ),
        );
        assert_eq!(changed.status, SshKeyTestStatus::HostKeyChanged);
        for stderr in [
            "ssh: Could not resolve hostname github.com: Name or service not known",
            "ssh: connect to host github.com port 22: Connection refused",
            "ssh: connect to host github.com port 22: Connection timed out",
            "ssh: connect to host github.com port 22: Network is unreachable",
        ] {
            assert_eq!(
                interpret_ssh_test("github.com", &out(255, "", stderr)).status,
                SshKeyTestStatus::Unreachable,
                "{stderr}"
            );
        }
        let mut slow = out(-1, "", "");
        slow.timed_out = true;
        assert_eq!(
            interpret_ssh_test("github.com", &slow).status,
            SshKeyTestStatus::TimedOut
        );
        let other = interpret_ssh_test(
            "github.com",
            &out(255, "", "kex_exchange_identification: algo raro\n"),
        );
        assert_eq!(other.status, SshKeyTestStatus::Failed);
        assert_eq!(other.message, "kex_exchange_identification: algo raro");
    }
}
