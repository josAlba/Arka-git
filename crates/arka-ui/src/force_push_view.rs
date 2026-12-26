//! F-08: qué hace el wizard de force push cuando git rechaza la operación (lógica pura).

/// Estado en el que queda el wizard tras un fallo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterFailure {
    /// El remoto no se ha movido: la confirmación escrita sigue valiendo para reintentar.
    KeepConfirmation,
    /// El remoto cambió: hay commits nuevos que se perderían y que nadie ha revisado. Se vuelve al
    /// paso de revisión y se borra la confirmación.
    ReviewAgain,
}

pub fn after_failure(code: &str) -> AfterFailure {
    if code == "git.lease-failed" {
        AfterFailure::ReviewAgain
    } else {
        AfterFailure::KeepConfirmation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_08_si_el_remoto_cambio_hay_que_revisar_y_confirmar_de_nuevo() {
        assert_eq!(after_failure("git.lease-failed"), AfterFailure::ReviewAgain);
    }

    #[test]
    fn f_08_un_fallo_de_red_conserva_la_confirmacion() {
        for code in ["git.network", "git.auth-failed", "git.cancelled"] {
            assert_eq!(after_failure(code), AfterFailure::KeepConfirmation);
        }
    }
}
