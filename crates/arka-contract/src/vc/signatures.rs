//! Firmas de commits y tags (F-31).

use serde::{Deserialize, Serialize};

/// F-31: resultado de la verificación (`%G?` de git: G, B, U, X, Y, R, E, N).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SignatureStatusDto {
    /// `G`: firma válida de una clave de confianza.
    Good,
    /// `B`: firma incorrecta (contenido manipulado o firma rota).
    Bad,
    /// `U`: firma válida, pero la clave no es de confianza o no está en `allowed_signers`.
    Untrusted,
    /// `X`: firma válida que ha caducado.
    ExpiredSignature,
    /// `Y`: firma válida hecha con una clave caducada.
    ExpiredKey,
    /// `R`: firma válida hecha con una clave revocada.
    RevokedKey,
    /// `E`: no se puede comprobar (normalmente falta la clave pública).
    CannotCheck,
    /// `N`: sin firma.
    Unsigned,
}

/// F-31: gravedad para la UI (badge verde, ámbar, rojo o sin badge).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SignatureLevelDto {
    Verified,
    Unverified,
    Invalid,
    Unsigned,
}

/// F-31: formato de la firma.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SignatureKindDto {
    Gpg,
    Ssh,
    X509,
}

/// F-31: firma de un commit o tag ya interpretada por el dominio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureDto {
    pub status: SignatureStatusDto,
    pub level: SignatureLevelDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<SignatureKindDto>,
    /// Firmante (`%GS`: UID de GPG o principal de SSH).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signer: Option<String>,
    /// Clave usada (`%GK`: id de GPG o huella `SHA256:` de SSH).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Huella de la clave (`%GF`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// Huella de la clave primaria (`%GP`), si la firma es de una subclave.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_fingerprint: Option<String>,
    /// Nivel de confianza (`%GT`: ultimate, fully, marginal, undefined, never).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust: Option<String>,
    /// Fecha de la firma (ISO 8601), solo con verificación completa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// Explicación del resultado en lenguaje llano.
    pub explanation: String,
}

/// F-31: firma de un commit del lote pedido.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitSignatureDto {
    pub hash: String,
    pub signature: SignatureDto,
}

/// F-31: firma de un tag anotado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagSignatureDto {
    pub name: String,
    pub signature: SignatureDto,
}

/// F-31: clave de confianza conocida (solo lectura).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustedKeyDto {
    pub kind: SignatureKindDto,
    /// Huella (GPG) o tipo y final de la clave pública (SSH).
    pub id: String,
    /// UIDs (GPG) o principales (SSH).
    #[serde(default)]
    pub user_ids: Vec<String>,
    /// Validez/confianza de GPG (`ultimate`, `full`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validity: Option<String>,
    /// Caducidad (ISO 8601), si la tiene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<String>,
}

/// F-31: claves de confianza del llavero GPG y de `gpg.ssh.allowedSignersFile`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustedKeysDto {
    /// `GNUPGHOME` efectivo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gnupg_home: Option<String>,
    /// `gpg` está instalado.
    pub gpg_available: bool,
    #[serde(default)]
    pub gpg_keys: Vec<TrustedKeyDto>,
    /// Ruta configurada en `gpg.ssh.allowedSignersFile`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_signers_file: Option<String>,
    #[serde(default)]
    pub ssh_keys: Vec<TrustedKeyDto>,
}

/// F-31.2: estado de firma de un lote de commits (los visibles del grafo).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcCommitSignatures {
    pub repo: String,
    pub hashes: Vec<String>,
}
message!(
    VcCommitSignatures,
    "vc.signatures",
    Query,
    Vec<CommitSignatureDto>
);

/// F-31.3: verificación completa de un commit (`git verify-commit`), con fecha de firma.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcCommitSignature {
    pub repo: String,
    pub hash: String,
}
message!(VcCommitSignature, "vc.commitSignature", Query, SignatureDto);

/// F-31.4: firma de los tags anotados (`git verify-tag`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcTagSignatures {
    pub repo: String,
}
message!(
    VcTagSignatures,
    "vc.tagSignatures",
    Query,
    Vec<TagSignatureDto>
);

/// F-31.5: claves de confianza conocidas (llavero GPG y `allowed_signers`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VcTrustedKeys {
    /// Repositorio cuya configuración local se tiene en cuenta (opcional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
}
message!(VcTrustedKeys, "vc.trustedKeys", Query, TrustedKeysDto);

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_31_firmas_serializan_en_camel_case_y_kebab_case() {
        let sig = SignatureDto {
            status: SignatureStatusDto::ExpiredKey,
            level: SignatureLevelDto::Unverified,
            kind: Some(SignatureKindDto::Gpg),
            signer: Some("Ana <ana@x>".into()),
            key: Some("ABCD".into()),
            fingerprint: None,
            primary_fingerprint: None,
            trust: None,
            date: None,
            explanation: "x".into(),
        };
        assert_eq!(
            serde_json::to_value(&sig).unwrap(),
            serde_json::json!({
                "status": "expired-key",
                "level": "unverified",
                "kind": "gpg",
                "signer": "Ana <ana@x>",
                "key": "ABCD",
                "explanation": "x"
            })
        );
        let q: VcCommitSignatures =
            serde_json::from_str(r#"{"repo":"/r","hashes":["abc1234"]}"#).unwrap();
        assert_eq!(q.hashes, vec!["abc1234"]);
        let keys = TrustedKeysDto::default();
        assert_eq!(
            serde_json::to_value(&keys).unwrap(),
            serde_json::json!({"gpgAvailable": false, "gpgKeys": [], "sshKeys": []})
        );
    }
}
