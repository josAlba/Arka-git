//! F-31: firmas de commits y tags (GPG/SSH) como modelo de dominio puro.
//!
//! git ya resume la verificación en `%G?` (G, B, U, X, Y, R, E, N) y sus campos `%GS`, `%GK`,
//! `%GF`, `%GP` y `%GT`; `git verify-commit --raw` / `git verify-tag --raw` añaden las líneas de
//! estado de GPG (con la fecha de la firma) o el texto de `ssh-keygen`. Aquí se interpreta todo
//! eso, sin E/S, y se traduce a un estado, una gravedad para la UI y una explicación.

use arka_contract::{
    SignatureDto, SignatureKindDto, SignatureLevelDto, SignatureStatusDto, TrustedKeyDto,
};

/// Formato de `git log` para un lote: `%H %G? %GS %GK %GF %GP %GT` separados por `\x1f` y
/// cada commit terminado en `\x1e`. Solo los commits con firma hacen que git invoque a GPG/SSH.
pub const SIGNATURE_LOG_FORMAT: &str = "%H%x1f%G?%x1f%GS%x1f%GK%x1f%GF%x1f%GP%x1f%GT%x1e";

/// Resultado de la verificación (`%G?`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SignatureStatus {
    Good,
    Bad,
    Untrusted,
    ExpiredSignature,
    ExpiredKey,
    RevokedKey,
    CannotCheck,
    Unsigned,
}

impl SignatureStatus {
    /// Interpreta el código de `%G?`; lo desconocido se trata como «no se puede comprobar».
    pub fn from_code(code: &str) -> Self {
        match code.trim() {
            "G" => Self::Good,
            "B" => Self::Bad,
            "U" => Self::Untrusted,
            "X" => Self::ExpiredSignature,
            "Y" => Self::ExpiredKey,
            "R" => Self::RevokedKey,
            "N" | "" => Self::Unsigned,
            _ => Self::CannotCheck,
        }
    }

    pub fn is_signed(self) -> bool {
        self != Self::Unsigned
    }

    /// Gravedad para la UI: verde solo con `G`; rojo con `B`; ámbar con el resto de firmas.
    pub fn level(self) -> SignatureLevelDto {
        match self {
            Self::Good => SignatureLevelDto::Verified,
            Self::Bad => SignatureLevelDto::Invalid,
            Self::Unsigned => SignatureLevelDto::Unsigned,
            Self::Untrusted
            | Self::ExpiredSignature
            | Self::ExpiredKey
            | Self::RevokedKey
            | Self::CannotCheck => SignatureLevelDto::Unverified,
        }
    }

    /// Explicación del resultado en lenguaje llano.
    pub fn explanation(self, kind: Option<SignatureKindDto>) -> &'static str {
        let ssh = kind == Some(SignatureKindDto::Ssh);
        match self {
            Self::Good if ssh => {
                "Firma verificada: la clave SSH está en allowed_signers para este firmante."
            }
            Self::Good => {
                "Firma verificada: la clave es de confianza y el contenido no ha cambiado."
            }
            Self::Bad => {
                "Firma inválida: el contenido no coincide con la firma. Puede haber sido manipulado."
            }
            Self::Untrusted if ssh => {
                "La firma es correcta, pero la clave SSH no está en allowed_signers para este firmante."
            }
            Self::Untrusted => {
                "La firma es correcta, pero la clave no es de confianza en tu llavero GPG."
            }
            Self::ExpiredSignature => "La firma es correcta, pero ha caducado.",
            Self::ExpiredKey => "La firma es correcta, pero se hizo con una clave ya caducada.",
            Self::RevokedKey => "La firma es correcta, pero la clave ha sido revocada.",
            Self::CannotCheck if ssh => {
                "No se puede comprobar: configura gpg.ssh.allowedSignersFile para verificar firmas SSH."
            }
            Self::CannotCheck => {
                "Clave desconocida: falta la clave pública en tu llavero, así que no se puede comprobar."
            }
            Self::Unsigned => "Sin firma.",
        }
    }

    pub fn to_dto(self) -> SignatureStatusDto {
        match self {
            Self::Good => SignatureStatusDto::Good,
            Self::Bad => SignatureStatusDto::Bad,
            Self::Untrusted => SignatureStatusDto::Untrusted,
            Self::ExpiredSignature => SignatureStatusDto::ExpiredSignature,
            Self::ExpiredKey => SignatureStatusDto::ExpiredKey,
            Self::RevokedKey => SignatureStatusDto::RevokedKey,
            Self::CannotCheck => SignatureStatusDto::CannotCheck,
            Self::Unsigned => SignatureStatusDto::Unsigned,
        }
    }
}

/// Firma de un commit o tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    pub status: SignatureStatus,
    pub kind: Option<SignatureKindDto>,
    pub signer: Option<String>,
    pub key: Option<String>,
    pub fingerprint: Option<String>,
    pub primary_fingerprint: Option<String>,
    pub trust: Option<String>,
    pub date: Option<String>,
}

impl Signature {
    pub fn unsigned() -> Self {
        Self::with_status(SignatureStatus::Unsigned)
    }

    fn with_status(status: SignatureStatus) -> Self {
        Self {
            status,
            kind: None,
            signer: None,
            key: None,
            fingerprint: None,
            primary_fingerprint: None,
            trust: None,
            date: None,
        }
    }

    pub fn is_signed(&self) -> bool {
        self.status.is_signed()
    }

    pub fn to_dto(&self) -> SignatureDto {
        SignatureDto {
            status: self.status.to_dto(),
            level: self.status.level(),
            kind: self.kind,
            signer: self.signer.clone(),
            key: self.key.clone(),
            fingerprint: self.fingerprint.clone(),
            primary_fingerprint: self.primary_fingerprint.clone(),
            trust: self.trust.clone(),
            date: self.date.clone(),
            explanation: self.status.explanation(self.kind).to_string(),
        }
    }
}

fn non_empty(raw: &str) -> Option<String> {
    let v = raw.trim();
    (!v.is_empty()).then(|| v.to_string())
}

/// Tipo de firma a partir de la clave de `%GK`: las huellas de SSH empiezan por `SHA256:`.
fn kind_of_key(key: Option<&str>) -> Option<SignatureKindDto> {
    key.map(|k| {
        if k.starts_with("SHA256:") {
            SignatureKindDto::Ssh
        } else {
            SignatureKindDto::Gpg
        }
    })
}

/// Interpreta la salida de `git log --format=SIGNATURE_LOG_FORMAT`.
pub fn parse_signature_log(stdout: &str) -> Vec<(String, Signature)> {
    stdout
        .split('\x1e')
        .filter_map(|record| {
            let record = record.trim_start_matches(['\n', '\r']);
            let fields: Vec<&str> = record.split('\x1f').collect();
            let hash = fields.first()?.trim();
            if hash.is_empty() {
                return None;
            }
            let field = |i: usize| fields.get(i).and_then(|f| non_empty(f));
            let status = SignatureStatus::from_code(fields.get(1).copied().unwrap_or_default());
            if !status.is_signed() {
                return Some((hash.to_string(), Signature::unsigned()));
            }
            let key = field(3);
            let trust = field(6).filter(|t| t != "undefined" || status == SignatureStatus::Good);
            Some((
                hash.to_string(),
                Signature {
                    status,
                    kind: kind_of_key(key.as_deref()),
                    signer: field(2),
                    fingerprint: field(4),
                    primary_fingerprint: field(5),
                    key,
                    trust,
                    date: None,
                },
            ))
        })
        .collect()
}

/// Segundos Unix → ISO 8601 (UTC).
fn iso_from_unix(raw: &str) -> Option<String> {
    let secs: i64 = raw.trim().parse().ok()?;
    chrono::DateTime::from_timestamp(secs, 0).map(|d| d.to_rfc3339())
}

/// Interpreta `git verify-commit --raw` / `git verify-tag --raw` (stdout y stderr juntos).
///
/// - GPG: líneas `[GNUPG:]` (`GOODSIG`, `BADSIG`, `EXPSIG`, `EXPKEYSIG`, `REVKEYSIG`, `ERRSIG`,
///   `VALIDSIG` con la fecha y la huella primaria, y `TRUST_*`).
/// - SSH: el texto de `ssh-keygen -Y verify` que reenvía git.
/// - Sin firma: salida vacía o `no signature found`.
pub fn parse_verify_output(raw: &str) -> Signature {
    if raw.contains("[GNUPG:]") {
        return parse_gpg_status(raw);
    }
    parse_ssh_output(raw)
}

fn parse_gpg_status(raw: &str) -> Signature {
    let mut sig = Signature::with_status(SignatureStatus::CannotCheck);
    sig.kind = Some(SignatureKindDto::Gpg);
    let mut decided = false;
    for line in raw.lines() {
        let Some(rest) = line.trim().strip_prefix("[GNUPG:] ") else {
            continue;
        };
        let mut parts = rest.splitn(3, ' ');
        let keyword = parts.next().unwrap_or_default();
        let first = parts.next().unwrap_or_default();
        let tail = parts.next().unwrap_or_default();
        let outcome = match keyword {
            "GOODSIG" => Some(SignatureStatus::Good),
            "BADSIG" => Some(SignatureStatus::Bad),
            "EXPSIG" => Some(SignatureStatus::ExpiredSignature),
            "EXPKEYSIG" => Some(SignatureStatus::ExpiredKey),
            "REVKEYSIG" => Some(SignatureStatus::RevokedKey),
            "ERRSIG" => Some(SignatureStatus::CannotCheck),
            _ => None,
        };
        if let Some(status) = outcome {
            if !decided {
                decided = true;
                sig.status = status;
                sig.key = non_empty(first);
                if keyword == "ERRSIG" {
                    // ERRSIG <keyid> <pkalgo> <hashalgo> <class> <time> <rc> [<fpr>]
                    let f: Vec<&str> = tail.split(' ').collect();
                    sig.date = f.get(3).and_then(|t| iso_from_unix(t));
                    sig.fingerprint = f.get(5).and_then(|v| non_empty(v));
                } else {
                    sig.signer = non_empty(tail);
                }
            }
            continue;
        }
        match keyword {
            "VALIDSIG" => {
                // VALIDSIG <fpr> <fecha> <ts> <exp> <ver> <res> <pk> <hash> <clase> [<fpr primaria>]
                sig.fingerprint = non_empty(first);
                let f: Vec<&str> = tail.split(' ').collect();
                sig.date = f.get(1).and_then(|t| iso_from_unix(t)).or(sig.date.take());
                sig.primary_fingerprint = f.get(8).and_then(|v| non_empty(v));
            }
            "SIG_ID" if sig.date.is_none() => {
                let f: Vec<&str> = tail.split(' ').collect();
                sig.date = f.get(1).and_then(|t| iso_from_unix(t));
            }
            "NO_PUBKEY" if sig.key.is_none() => sig.key = non_empty(first),
            k if k.starts_with("TRUST_") => {
                let level = k.trim_start_matches("TRUST_").to_lowercase();
                if level == "never" && sig.status == SignatureStatus::Good {
                    sig.status = SignatureStatus::Untrusted;
                }
                sig.trust = Some(level);
            }
            _ => {}
        }
    }
    if !decided {
        sig.status = SignatureStatus::CannotCheck;
    }
    sig
}

/// `... signature for <principal> with <ALG> key SHA256:...` o `... signature with <ALG> key ...`.
fn ssh_key_of(line: &str) -> Option<String> {
    line.split_whitespace()
        .find(|w| w.starts_with("SHA256:"))
        .map(str::to_string)
}

fn parse_ssh_output(raw: &str) -> Signature {
    let text = raw.trim();
    let lower = text.to_lowercase();
    if text.is_empty() || lower.contains("no signature found") {
        return Signature::unsigned();
    }
    let mut sig = Signature::with_status(SignatureStatus::CannotCheck);
    sig.kind = Some(SignatureKindDto::Ssh);
    if lower.contains("incorrect signature") {
        sig.status = SignatureStatus::Bad;
        return sig;
    }
    if let Some(line) = text.lines().find(|l| l.trim_start().starts_with("Good ")) {
        sig.key = ssh_key_of(line);
        let signer = line
            .split_once(" signature for ")
            .and_then(|(_, rest)| rest.rsplit_once(" with "))
            .and_then(|(principal, _)| non_empty(principal));
        sig.status = if signer.is_some() && !lower.contains("no principal matched") {
            SignatureStatus::Good
        } else {
            SignatureStatus::Untrusted
        };
        sig.signer = signer;
        return sig;
    }
    sig.key = text.lines().find_map(ssh_key_of);
    sig
}

fn gpg_validity(code: &str) -> Option<String> {
    let label = match code {
        "u" => "ultimate",
        "f" => "full",
        "m" => "marginal",
        "n" => "never",
        "e" => "expired",
        "r" => "revoked",
        "i" => "invalid",
        "d" => "disabled",
        "-" | "q" | "o" | "" => "unknown",
        _ => return None,
    };
    Some(label.to_string())
}

/// `gpg --with-colons` escapa los `:` y otros bytes como `\xNN`.
fn unescape_colons(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find("\\x") {
        out.push_str(&rest[..i]);
        let hex = rest.get(i + 2..i + 4).unwrap_or_default();
        match u8::from_str_radix(hex, 16) {
            Ok(b) if hex.len() == 2 => {
                out.push(char::from(b));
                rest = &rest[i + 4..];
            }
            _ => {
                out.push_str("\\x");
                rest = &rest[i + 2..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Interpreta `gpg --list-keys --with-colons`: una entrada por clave primaria (`pub`) con su
/// huella, validez, caducidad y UIDs.
pub fn parse_gpg_keys(colons: &str) -> Vec<TrustedKeyDto> {
    let mut keys: Vec<TrustedKeyDto> = Vec::new();
    // La primera `fpr` tras `pub` es la de la clave primaria; las de `sub` se ignoran.
    let mut want_fpr = false;
    for line in colons.lines() {
        let f: Vec<&str> = line.split(':').collect();
        match f.first().copied() {
            Some("pub") => {
                keys.push(TrustedKeyDto {
                    kind: SignatureKindDto::Gpg,
                    id: f.get(4).copied().unwrap_or_default().to_string(),
                    user_ids: Vec::new(),
                    validity: f.get(1).and_then(|v| gpg_validity(v)),
                    expires: f.get(6).and_then(|t| iso_from_unix(t)),
                });
                want_fpr = true;
            }
            Some("fpr") if want_fpr => {
                if let (Some(key), Some(fpr)) =
                    (keys.last_mut(), f.get(9).and_then(|v| non_empty(v)))
                {
                    key.id = fpr;
                }
                want_fpr = false;
            }
            Some("uid") => {
                if let (Some(key), Some(uid)) =
                    (keys.last_mut(), f.get(9).and_then(|v| non_empty(v)))
                {
                    key.user_ids.push(unescape_colons(&uid));
                }
            }
            Some("sub") => want_fpr = false,
            _ => {}
        }
    }
    keys
}

fn is_ssh_key_type(token: &str) -> bool {
    token.starts_with("ssh-") || token.starts_with("ecdsa-") || token.starts_with("sk-")
}

/// Interpreta un `allowed_signers` (`principales [opciones] tipo clave [comentario]`).
pub fn parse_allowed_signers(content: &str) -> Vec<TrustedKeyDto> {
    content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|line| {
            let tokens: Vec<&str> = line.split_whitespace().collect();
            let principals = tokens.first()?;
            let at = tokens.iter().skip(1).position(|t| is_ssh_key_type(t))? + 1;
            let key_type = tokens[at];
            let blob = tokens.get(at + 1)?;
            let tail: String = blob
                .chars()
                .rev()
                .take(12)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            Some(TrustedKeyDto {
                kind: SignatureKindDto::Ssh,
                id: format!("{key_type} …{tail}"),
                user_ids: principals
                    .trim_matches('"')
                    .split(',')
                    .filter(|p| !p.is_empty())
                    .map(str::to_string)
                    .collect(),
                validity: None,
                expires: None,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FPR: &str = "EFA12710B1E067127B8E4C74D0926A17F7AAABDD";

    #[test]
    fn f_31_mapea_todos_los_codigos_de_g_a_su_gravedad() {
        use SignatureLevelDto::*;
        let cases = [
            ("G", Verified),
            ("B", Invalid),
            ("U", Unverified),
            ("X", Unverified),
            ("Y", Unverified),
            ("R", Unverified),
            ("E", Unverified),
            ("N", Unsigned),
            ("?", Unverified),
        ];
        for (code, level) in cases {
            assert_eq!(SignatureStatus::from_code(code).level(), level, "{code}");
        }
        assert!(!SignatureStatus::from_code("N").is_signed());
    }

    #[test]
    fn f_31_cada_estado_tiene_explicacion_y_ssh_la_matiza() {
        let gpg = SignatureStatus::CannotCheck.explanation(Some(SignatureKindDto::Gpg));
        let ssh = SignatureStatus::CannotCheck.explanation(Some(SignatureKindDto::Ssh));
        assert!(gpg.contains("Clave desconocida"));
        assert!(ssh.contains("allowedSignersFile"));
        assert!(
            SignatureStatus::Bad
                .explanation(None)
                .contains("manipulado")
        );
        let dto = Signature::unsigned().to_dto();
        assert_eq!(dto.status, SignatureStatusDto::Unsigned);
        assert_eq!(dto.level, SignatureLevelDto::Unsigned);
    }

    #[test]
    fn f_31_interpreta_el_lote_de_git_log_con_firmas_gpg_ssh_y_sin_firma() {
        let out = format!(
            "aaa1\x1fG\x1fArka Test <arka@test.local>\x1fD0926A17F7AAABDD\x1f{FPR}\x1f{FPR}\x1fultimate\x1e\n\
             bbb2\x1fN\x1f\x1f\x1f\x1f\x1fundefined\x1e\n\
             ccc3\x1fU\x1f\x1fSHA256:G8Lv\x1fSHA256:G8Lv\x1f\x1fundefined\x1e\n\
             ddd4\x1fE\x1f\x1fD0926A17F7AAABDD\x1f\x1f\x1fundefined\x1e\n"
        );
        let parsed = parse_signature_log(&out);
        assert_eq!(parsed.len(), 4);
        let (hash, good) = &parsed[0];
        assert_eq!(hash, "aaa1");
        assert_eq!(good.status, SignatureStatus::Good);
        assert_eq!(good.kind, Some(SignatureKindDto::Gpg));
        assert_eq!(good.signer.as_deref(), Some("Arka Test <arka@test.local>"));
        assert_eq!(good.fingerprint.as_deref(), Some(FPR));
        assert_eq!(good.trust.as_deref(), Some("ultimate"));
        assert_eq!(parsed[1].1, Signature::unsigned());
        assert_eq!(parsed[2].1.status, SignatureStatus::Untrusted);
        assert_eq!(parsed[2].1.kind, Some(SignatureKindDto::Ssh));
        assert_eq!(parsed[2].1.trust, None);
        assert_eq!(parsed[3].1.status, SignatureStatus::CannotCheck);
        assert_eq!(parsed[3].1.key.as_deref(), Some("D0926A17F7AAABDD"));
    }

    #[test]
    fn f_31_verify_gpg_valido_trae_huella_primaria_fecha_y_confianza() {
        let raw = format!(
            "[GNUPG:] NEWSIG\n[GNUPG:] KEY_CONSIDERED {FPR} 0\n\
             [GNUPG:] SIG_ID GMVO 2026-12-08 1796762380\n\
             [GNUPG:] GOODSIG D0926A17F7AAABDD Arka Test <arka@test.local>\n\
             [GNUPG:] VALIDSIG {FPR} 2026-12-08 1796762380 0 4 0 22 10 00 {FPR}\n\
             [GNUPG:] TRUST_ULTIMATE 0 pgp\n"
        );
        let sig = parse_verify_output(&raw);
        assert_eq!(sig.status, SignatureStatus::Good);
        assert_eq!(sig.kind, Some(SignatureKindDto::Gpg));
        assert_eq!(sig.key.as_deref(), Some("D0926A17F7AAABDD"));
        assert_eq!(sig.signer.as_deref(), Some("Arka Test <arka@test.local>"));
        assert_eq!(sig.fingerprint.as_deref(), Some(FPR));
        assert_eq!(sig.primary_fingerprint.as_deref(), Some(FPR));
        assert_eq!(sig.trust.as_deref(), Some("ultimate"));
        assert_eq!(sig.date.as_deref(), Some("2026-12-08T20:39:40+00:00"));
    }

    #[test]
    fn f_31_verify_gpg_manipulado_clave_desconocida_y_confianza_nula() {
        let bad = parse_verify_output(
            "[GNUPG:] NEWSIG\n[GNUPG:] BADSIG D0926A17F7AAABDD Arka Test <arka@test.local>\n",
        );
        assert_eq!(bad.status, SignatureStatus::Bad);
        assert_eq!(bad.to_dto().level, SignatureLevelDto::Invalid);
        let unknown = parse_verify_output(&format!(
            "[GNUPG:] NEWSIG\n[GNUPG:] ERRSIG D0926A17F7AAABDD 22 10 00 1796762380 9 {FPR}\n\
             [GNUPG:] NO_PUBKEY D0926A17F7AAABDD\n[GNUPG:] FAILURE gpg-exit 33554433\n"
        ));
        assert_eq!(unknown.status, SignatureStatus::CannotCheck);
        assert_eq!(unknown.key.as_deref(), Some("D0926A17F7AAABDD"));
        assert_eq!(unknown.fingerprint.as_deref(), Some(FPR));
        assert!(unknown.date.is_some());
        let never =
            parse_verify_output("[GNUPG:] GOODSIG AB Ana <a@x>\n[GNUPG:] TRUST_NEVER 0 pgp\n");
        assert_eq!(never.status, SignatureStatus::Untrusted);
        let expired_key = parse_verify_output("[GNUPG:] EXPKEYSIG AB Ana <a@x>\n");
        assert_eq!(expired_key.status, SignatureStatus::ExpiredKey);
        let revoked = parse_verify_output("[GNUPG:] REVKEYSIG AB Ana <a@x>\n");
        assert_eq!(revoked.status, SignatureStatus::RevokedKey);
    }

    #[test]
    fn f_31_verify_ssh_valido_sin_principal_manipulado_y_sin_firma() {
        let good = parse_verify_output(
            "Good \"git\" signature for arka@test.local with ED25519 key SHA256:G8Lv\n",
        );
        assert_eq!(good.status, SignatureStatus::Good);
        assert_eq!(good.kind, Some(SignatureKindDto::Ssh));
        assert_eq!(good.signer.as_deref(), Some("arka@test.local"));
        assert_eq!(good.key.as_deref(), Some("SHA256:G8Lv"));
        let untrusted = parse_verify_output(
            "Good \"git\" signature with ED25519 key SHA256:G8Lv\nNo principal matched.\n",
        );
        assert_eq!(untrusted.status, SignatureStatus::Untrusted);
        assert_eq!(untrusted.signer, None);
        let bad = parse_verify_output(
            "Could not verify signature.\nSignature verification failed: incorrect signature\n",
        );
        assert_eq!(bad.status, SignatureStatus::Bad);
        let unconfigured = parse_verify_output(
            "error: gpg.ssh.allowedSignersFile needs to be configured and exist for ssh signature verification\n",
        );
        assert_eq!(unconfigured.status, SignatureStatus::CannotCheck);
        assert_eq!(parse_verify_output(""), Signature::unsigned());
        assert_eq!(
            parse_verify_output("error: no signature found\n"),
            Signature::unsigned()
        );
    }

    #[test]
    fn f_31_lista_claves_gpg_con_huella_validez_caducidad_y_uids() {
        let colons = format!(
            "tru::1:1796762380:0:3:1:5\n\
             pub:u:255:22:D0926A17F7AAABDD:1796762380:1900000000::u:::scSC:::::ed25519:::0:\n\
             fpr:::::::::{FPR}:\n\
             uid:u::::1796762380::HASH::Arka Test \\x3cdev\\x3a1\\x3e <arka@test.local>::::::::::0:\n\
             sub:u:255:18:1111111111111111:1796762380::::::e:::::cv25519::\n\
             fpr:::::::::2222222222222222222222222222222222222222:\n\
             pub:e:255:22:AAAA:1:2::-:::sc::::::::0:\n"
        );
        let keys = parse_gpg_keys(&colons);
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0].id, FPR);
        assert_eq!(keys[0].validity.as_deref(), Some("ultimate"));
        assert_eq!(
            keys[0].user_ids,
            vec!["Arka Test <dev:1> <arka@test.local>".to_string()]
        );
        assert!(keys[0].expires.is_some());
        assert_eq!(keys[1].id, "AAAA");
        assert_eq!(keys[1].validity.as_deref(), Some("expired"));
    }

    #[test]
    fn f_31_lista_allowed_signers_con_opciones_y_comentarios() {
        let content = "# equipo\n\
             ana@x.dev,ana@y.dev ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFakeKeyFakeKey123 ana\n\
             \n\
             bob@x.dev namespaces=\"git\" ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAA\n\
             roto-sin-clave\n";
        let keys = parse_allowed_signers(content);
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0].kind, SignatureKindDto::Ssh);
        assert_eq!(keys[0].user_ids, vec!["ana@x.dev", "ana@y.dev"]);
        assert_eq!(keys[0].id, "ssh-ed25519 …eyFakeKey123");
        assert!(keys[1].id.starts_with("ecdsa-sha2-nistp256 …"));
        assert_eq!(keys[1].user_ids, vec!["bob@x.dev"]);
    }
}
