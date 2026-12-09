use arka_contract::{ErrorDto, HookFailureDto};

/// Error de negocio con código estable (p. ej. `branch.invalid-name`). Nunca se usa `panic!` para reglas de negocio.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{code}: {message}")]
pub struct DomainError {
    pub code: String,
    pub message: String,
    /// F-29.2: detalle del hook que hizo fallar la operación (salida y código).
    pub hook: Option<Box<HookFailureDto>>,
}

impl DomainError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            hook: None,
        }
    }

    /// F-29.2: adjunta la salida del hook que falló.
    pub fn with_hook(mut self, hook: HookFailureDto) -> Self {
        self.hook = Some(Box::new(hook));
        self
    }
}

impl From<DomainError> for ErrorDto {
    fn from(e: DomainError) -> Self {
        ErrorDto {
            code: e.code,
            message: e.message,
            hook: e.hook,
        }
    }
}

pub type AppResult<T> = Result<T, DomainError>;

/// Atajo: `fail("code", "mensaje")` → `Err(DomainError)`.
pub fn fail<T>(code: &str, message: impl Into<String>) -> AppResult<T> {
    Err(DomainError::new(code, message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fail_envuelve_un_domain_error() {
        let r: AppResult<()> = fail("x.code", "mensaje");
        assert_eq!(r, Err(DomainError::new("x.code", "mensaje")));
    }

    #[test]
    fn domain_error_se_convierte_en_un_dto_plano_y_se_muestra_con_su_codigo() {
        let e = DomainError::new("branch.invalid-name", "Nombre de rama no válido");
        assert_eq!(
            e.to_string(),
            "branch.invalid-name: Nombre de rama no válido"
        );
        let dto: ErrorDto = e.into();
        assert_eq!(
            serde_json::to_string(&dto).unwrap(),
            r#"{"code":"branch.invalid-name","message":"Nombre de rama no válido"}"#
        );
    }

    #[test]
    fn f_29_el_detalle_del_hook_llega_al_dto() {
        let e = DomainError::new("git.hook-failed", "pre-commit").with_hook(HookFailureDto {
            hook: "pre-commit".into(),
            exit_code: 1,
            stdout: String::new(),
            stderr: "lint".into(),
            duration_ms: 3,
        });
        let dto: ErrorDto = e.into();
        assert_eq!(dto.hook.unwrap().exit_code, 1);
    }
}
