//! F-32: lógica pura de la vista de claves SSH (se prueba en nativo).
//!
//! La validación que manda está en el dominio (`arka-core::ssh::domain::keys`); aquí solo hay
//! comprobaciones tempranas para deshabilitar botones y ayudas de presentación.

use arka_contract::{SshKeyDto, SshKeyTestStatus};

/// Igual que `KeyName` del dominio: un segmento `[A-Za-z0-9._@-]` sin `-`/`.` inicial ni `.pub`.
pub fn key_name_looks_valid(raw: &str) -> bool {
    let name = raw.trim();
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'))
        && !name.starts_with(['-', '.'])
        && !name.contains("..")
        && !name.ends_with(".pub")
}

/// Problema de la passphrase del wizard (vacía = sin passphrase).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassphraseIssue {
    TooShort,
    Mismatch,
}

/// `ssh-keygen` exige al menos 5 caracteres; la confirmación debe coincidir.
pub fn passphrase_issue(passphrase: &str, confirmation: &str) -> Option<PassphraseIssue> {
    if passphrase.is_empty() && confirmation.is_empty() {
        return None;
    }
    if passphrase.chars().count() < 5 {
        return Some(PassphraseIssue::TooShort);
    }
    (passphrase != confirmation).then_some(PassphraseIssue::Mismatch)
}

/// Clase CSS del resultado de «Probar conexión».
pub fn test_status_slug(status: SshKeyTestStatus) -> &'static str {
    match status {
        SshKeyTestStatus::Authenticated => "ok",
        SshKeyTestStatus::Denied => "denied",
        SshKeyTestStatus::HostKeyChanged => "host-key",
        SshKeyTestStatus::Unreachable => "unreachable",
        SshKeyTestStatus::TimedOut => "timeout",
        SshKeyTestStatus::Failed => "failed",
    }
}

/// Título por defecto al subir la clave a GitHub: comentario o nombre de archivo.
pub fn default_upload_title(key: &SshKeyDto) -> String {
    let comment = key.comment.trim();
    let base = if comment.is_empty() {
        key.name.as_str()
    } else {
        comment
    };
    format!("Arka Git · {base}")
}

/// `ED25519 · 256 bits` para la ficha de la clave.
pub fn key_kind_label(key: &SshKeyDto) -> String {
    match key.bits {
        Some(bits) => format!("{} · {bits}", key.key_type),
        None => key.key_type.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_32_2_nombre_de_clave_valido_como_en_el_dominio() {
        assert!(key_name_looks_valid("id_ed25519"));
        assert!(key_name_looks_valid("trabajo@portatil"));
        for bad in ["", "../x", "a/b", "-o", ".oculta", "id.pub", "con espacio"] {
            assert!(!key_name_looks_valid(bad), "{bad}");
        }
    }

    #[test]
    fn f_32_2_passphrase_opcional_con_confirmacion() {
        assert_eq!(passphrase_issue("", ""), None);
        assert_eq!(
            passphrase_issue("1234", "1234"),
            Some(PassphraseIssue::TooShort)
        );
        assert_eq!(
            passphrase_issue("cinco", "cinca"),
            Some(PassphraseIssue::Mismatch)
        );
        assert_eq!(
            passphrase_issue("", "algo"),
            Some(PassphraseIssue::TooShort)
        );
        assert_eq!(passphrase_issue("cinco", "cinco"), None);
    }

    #[test]
    fn f_32_3_presentacion_de_la_clave_y_del_resultado() {
        let key = SshKeyDto {
            name: "id_ed25519".into(),
            key_type: "ED25519".into(),
            bits: Some(256),
            ..SshKeyDto::default()
        };
        assert_eq!(key_kind_label(&key), "ED25519 · 256");
        assert_eq!(default_upload_title(&key), "Arka Git · id_ed25519");
        let with_comment = SshKeyDto {
            comment: "ana@ejemplo.com".into(),
            bits: None,
            ..key
        };
        assert_eq!(
            default_upload_title(&with_comment),
            "Arka Git · ana@ejemplo.com"
        );
        assert_eq!(key_kind_label(&with_comment), "ED25519");
        assert_eq!(test_status_slug(SshKeyTestStatus::Authenticated), "ok");
        assert_eq!(
            test_status_slug(SshKeyTestStatus::HostKeyChanged),
            "host-key"
        );
    }
}
