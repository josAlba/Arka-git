use arka_contract::ErrorDto;

/// Error de negocio con código estable (p. ej. `branch.invalid-name`). Nunca se usa `panic!` para reglas de negocio.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{code}: {message}")]
pub struct DomainError {
    pub code: String,
    pub message: String,
}

impl DomainError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self { code: code.into(), message: message.into() }
    }
}

impl From<DomainError> for ErrorDto {
    fn from(e: DomainError) -> Self {
        ErrorDto { code: e.code, message: e.message }
    }
}

pub type AppResult<T> = Result<T, DomainError>;

/// Atajo: `fail("code", "mensaje")` → `Err(DomainError)`.
pub fn fail<T>(code: &str, message: impl Into<String>) -> AppResult<T> {
    Err(DomainError::new(code, message))
}
