//! #280: reglas de Traer / Actualizar / Publicar compartidas por la barra, los atajos de
//! teclado (`Mod+Shift+F/L/P`) y la paleta de comandos.
//!
//! La barra deshabilita los botones cuando la operación no tiene sentido; los atajos y la
//! paleta no ven esos botones, así que aplican aquí las mismas reglas y, si no se puede,
//! explican por qué en lugar de lanzar una orden que git rechazaría.

use crate::i18n::t;

/// #362: cada cuánto se mira si terminó la operación de red que bloquea el push tras commit.
pub const NETWORK_POLL_MS: u32 = 300;
/// #362: pasado este tiempo se avisa de que el push no se ha hecho.
pub const NETWORK_WAIT_MS: u32 = 120_000;

/// ¿Se sigue esperando a que quede libre la red?
pub fn keeps_waiting(waited_ms: u32) -> bool {
    waited_ms < NETWORK_WAIT_MS
}

/// Lo que pide el usuario.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncRequest {
    Fetch,
    Pull,
    Push,
}

/// Estado del repositorio que importa para sincronizar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncState {
    /// Hay al menos un remoto configurado.
    pub has_remote: bool,
    /// Hay una rama actual (no es HEAD desacoplado).
    pub on_branch: bool,
    /// La rama actual sigue a una rama remota.
    pub has_upstream: bool,
}

/// Por qué no se puede sincronizar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncBlock {
    NoRemote,
    Detached,
    NoUpstream,
}

/// Qué hacer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncDecision {
    Fetch,
    Pull,
    Push,
    /// Publicar la rama por primera vez (`push --set-upstream`).
    Publish,
    Blocked(SyncBlock),
}

/// Aplica las reglas de la barra:
///
/// - Traer: necesita un remoto.
/// - Actualizar: necesita remoto, rama y rama remota que seguir.
/// - Publicar: necesita remoto y rama; sin rama remota, publica la rama (`Publish`).
pub fn decide_sync(request: SyncRequest, state: SyncState) -> SyncDecision {
    if !state.has_remote {
        return SyncDecision::Blocked(SyncBlock::NoRemote);
    }
    match request {
        SyncRequest::Fetch => SyncDecision::Fetch,
        _ if !state.on_branch => SyncDecision::Blocked(SyncBlock::Detached),
        SyncRequest::Pull if !state.has_upstream => SyncDecision::Blocked(SyncBlock::NoUpstream),
        SyncRequest::Pull => SyncDecision::Pull,
        SyncRequest::Push if state.has_upstream => SyncDecision::Push,
        SyncRequest::Push => SyncDecision::Publish,
    }
}

impl SyncBlock {
    /// Título del aviso.
    pub fn title(self) -> String {
        match self {
            SyncBlock::NoRemote => t("repo.sync_no_remote"),
            SyncBlock::Detached => t("repo.sync_detached"),
            SyncBlock::NoUpstream => t("repo.sync_no_upstream"),
        }
    }

    /// Qué hacer para poder sincronizar.
    pub fn hint(self) -> String {
        match self {
            SyncBlock::NoRemote => t("repo.sync_no_remote_hint"),
            SyncBlock::Detached => t("repo.sync_detached_hint"),
            SyncBlock::NoUpstream => t("repo.sync_no_upstream_hint"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const READY: SyncState = SyncState {
        has_remote: true,
        on_branch: true,
        has_upstream: true,
    };

    #[test]
    fn i362_el_push_tras_commit_espera_a_la_red_pero_no_para_siempre() {
        assert!(keeps_waiting(0));
        assert!(keeps_waiting(NETWORK_WAIT_MS - NETWORK_POLL_MS));
        assert!(!keeps_waiting(NETWORK_WAIT_MS));
    }

    #[test]
    fn issue_280_con_rama_remota_publicar_es_push_y_actualizar_es_pull() {
        assert_eq!(decide_sync(SyncRequest::Push, READY), SyncDecision::Push);
        assert_eq!(decide_sync(SyncRequest::Pull, READY), SyncDecision::Pull);
        assert_eq!(decide_sync(SyncRequest::Fetch, READY), SyncDecision::Fetch);
    }

    #[test]
    fn issue_280_sin_rama_remota_publicar_publica_la_rama_y_actualizar_avisa() {
        let state = SyncState {
            has_upstream: false,
            ..READY
        };
        assert_eq!(decide_sync(SyncRequest::Push, state), SyncDecision::Publish);
        assert_eq!(
            decide_sync(SyncRequest::Pull, state),
            SyncDecision::Blocked(SyncBlock::NoUpstream)
        );
        assert_eq!(decide_sync(SyncRequest::Fetch, state), SyncDecision::Fetch);
    }

    #[test]
    fn issue_280_sin_remoto_no_se_sincroniza_nada() {
        let state = SyncState {
            has_remote: false,
            on_branch: true,
            has_upstream: false,
        };
        for request in [SyncRequest::Fetch, SyncRequest::Pull, SyncRequest::Push] {
            assert_eq!(
                decide_sync(request, state),
                SyncDecision::Blocked(SyncBlock::NoRemote)
            );
        }
    }

    #[test]
    fn issue_280_con_head_desacoplado_solo_se_puede_traer() {
        let state = SyncState {
            on_branch: false,
            has_upstream: false,
            ..READY
        };
        assert_eq!(decide_sync(SyncRequest::Fetch, state), SyncDecision::Fetch);
        assert_eq!(
            decide_sync(SyncRequest::Push, state),
            SyncDecision::Blocked(SyncBlock::Detached)
        );
        assert_eq!(
            decide_sync(SyncRequest::Pull, state),
            SyncDecision::Blocked(SyncBlock::Detached)
        );
    }

    #[test]
    fn issue_280_cada_aviso_tiene_titulo_y_explicacion() {
        for block in [
            SyncBlock::NoRemote,
            SyncBlock::Detached,
            SyncBlock::NoUpstream,
        ] {
            assert!(!block.title().starts_with("repo."), "{block:?}");
            assert!(!block.hint().starts_with("repo."), "{block:?}");
        }
    }
}
