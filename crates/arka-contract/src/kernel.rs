//! Núcleo del contrato: [`Message`], [`MessageKind`], errores y validación genérica.

use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// Clase de mensaje CQRS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageKind {
    Query,
    Command,
}

/// Mensaje tipado: la UI lo envía y el backend lo despacha a su handler por `TYPE`.
pub trait Message: Serialize + DeserializeOwned + Send + 'static {
    const TYPE: &'static str;
    const KIND: MessageKind;
    type Output: Serialize + DeserializeOwned + Send + 'static;
}

/// Error serializado que cruza el IPC (código estable + mensaje legible).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorDto {
    pub code: String,
    pub message: String,
    /// F-29.2: un hook de git hizo fallar la operación (salida y código para el panel de detalle).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook: Option<Box<HookFailureDto>>,
}

impl ErrorDto {
    /// Error sin detalle de hook.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            hook: None,
        }
    }
}

/// F-29.2: hook que falló durante una operación de git (commit, push, checkout…).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookFailureDto {
    pub hook: String,
    pub exit_code: i32,
    /// Salida de la operación (git redirige la de los hooks de commit a stderr).
    #[serde(default)]
    pub stdout: String,
    #[serde(default)]
    pub stderr: String,
    #[serde(default)]
    pub duration_ms: u64,
}

/// Implementa [`Message`] para un `struct` del contrato a partir de su `TYPE`, su clase y su `Output`.
macro_rules! message {
    ($name:ident, $ty:literal, $kind:ident, $out:ty) => {
        impl $crate::Message for $name {
            const TYPE: &'static str = $ty;
            const KIND: $crate::MessageKind = $crate::MessageKind::$kind;
            type Output = $out;
        }
    };
}

/// Validación genérica para formularios (la regla vive en el dominio).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationDto {
    pub valid: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Valor por defecto `true` para campos `#[serde(default = "default_true")]`.
pub(crate) fn default_true() -> bool {
    true
}
