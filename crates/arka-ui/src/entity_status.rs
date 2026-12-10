//! #278: un único estado (chip) por entidad, calculado aquí para que la vista no combine
//! varias insignias que se contradigan («Al día» junto a «↓2», «Al día» junto a «Nunca»…).
//!
//! Lógica pura: se prueba en nativo y la UI solo traduce cada variante a su texto.

use arka_contract::{
    GhStatusDto, IdentityScope, MemoryPhaseDto, MemoryStatusDto, SubmoduleDto, SubmoduleStateDto,
};

/// Tono del chip; coincide con las variantes de `.health-pill`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Warn,
    Danger,
    /// Trabajo en curso.
    Live,
    Neutral,
}

impl Tone {
    /// Clase CSS del chip (`health-pill …`).
    pub fn pill_class(self) -> &'static str {
        match self {
            Tone::Ok => "health-pill ok",
            Tone::Warn => "health-pill warn",
            Tone::Danger => "health-pill danger",
            Tone::Live => "health-pill live",
            Tone::Neutral => "health-pill",
        }
    }
}

// ─────────────── Dependencias (F-26) ───────────────

/// Estado único de un submódulo en la tabla de Dependencias.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmoduleStatus {
    Conflict,
    Uninitialized,
    /// Archivos modificados o sin seguimiento dentro del submódulo.
    LocalChanges,
    /// El commit actual no es el que registra el repositorio.
    CommitDiffers,
    /// Su rama remota tiene commits nuevos (según el último fetch).
    UpdateAvailable,
    UpToDate,
}

impl SubmoduleStatus {
    pub fn tone(self) -> Tone {
        match self {
            SubmoduleStatus::Conflict => Tone::Danger,
            SubmoduleStatus::Uninitialized => Tone::Neutral,
            SubmoduleStatus::LocalChanges
            | SubmoduleStatus::CommitDiffers
            | SubmoduleStatus::UpdateAvailable => Tone::Warn,
            SubmoduleStatus::UpToDate => Tone::Ok,
        }
    }
}

/// #278: lo más urgente manda; «Al día» solo si no queda nada pendiente.
pub fn submodule_status(s: &SubmoduleDto) -> SubmoduleStatus {
    match s.state {
        SubmoduleStateDto::Conflict => SubmoduleStatus::Conflict,
        SubmoduleStateDto::Uninitialized => SubmoduleStatus::Uninitialized,
        _ if s.dirty || s.state == SubmoduleStateDto::Modified => SubmoduleStatus::LocalChanges,
        SubmoduleStateDto::CommitDiffers => SubmoduleStatus::CommitDiffers,
        _ if s.behind.unwrap_or(0) > 0 => SubmoduleStatus::UpdateAvailable,
        _ => SubmoduleStatus::UpToDate,
    }
}

/// #278: texto `↑a ↓b` sin ceros. Si la fila ya ofrece «Ver N commits nuevos», el `↓` sobra.
pub fn tracking_label(s: &SubmoduleDto, behind_shown_elsewhere: bool) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(a) = s.ahead.filter(|a| *a > 0) {
        parts.push(format!("↑{a}"));
    }
    if let Some(b) = s.behind.filter(|b| *b > 0 && !behind_shown_elsewhere) {
        parts.push(format!("↓{b}"));
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

// ─────────────── Memoria (F-21) ───────────────

/// Frescura del índice frente al repositorio (también la usa el repo map).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    /// HEAD avanzó desde la última indexación.
    Stale,
    /// Hay cambios en el árbol de trabajo que el índice no recoge.
    Unindexed,
    UpToDate,
}

pub fn freshness(stale: bool, dirty: bool) -> Freshness {
    if stale {
        Freshness::Stale
    } else if dirty {
        Freshness::Unindexed
    } else {
        Freshness::UpToDate
    }
}

/// Estado único de la memoria del repositorio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryState {
    Disabled,
    Error,
    Indexing,
    Paused,
    /// Nunca se ha indexado.
    NotIndexed,
    Indexed(Freshness),
}

impl MemoryState {
    pub fn tone(self) -> Tone {
        match self {
            MemoryState::Error => Tone::Danger,
            MemoryState::Indexing => Tone::Live,
            MemoryState::Disabled | MemoryState::NotIndexed => Tone::Neutral,
            MemoryState::Paused | MemoryState::Indexed(Freshness::Stale | Freshness::Unindexed) => {
                Tone::Warn
            }
            MemoryState::Indexed(Freshness::UpToDate) => Tone::Ok,
        }
    }
}

/// #278: un solo estado coherente con «Última indexación».
pub fn memory_state(s: &MemoryStatusDto) -> MemoryState {
    if !s.enabled || s.phase == MemoryPhaseDto::Disabled {
        MemoryState::Disabled
    } else if s.phase == MemoryPhaseDto::Error {
        MemoryState::Error
    } else if s.running {
        MemoryState::Indexing
    } else if s.phase == MemoryPhaseDto::Paused {
        MemoryState::Paused
    } else if s.indexed_rev.is_none() {
        MemoryState::NotIndexed
    } else {
        MemoryState::Indexed(freshness(s.stale, s.dirty))
    }
}

/// Valor de «Última indexación».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastIndexed<'a> {
    At(&'a str),
    /// Hay índice pero el backend no conoce la fecha: no decimos «Nunca».
    Unknown,
    Never,
}

pub fn last_indexed(s: &MemoryStatusDto) -> LastIndexed<'_> {
    match (s.last_indexed_at.as_deref(), &s.indexed_rev) {
        (Some(at), _) => LastIndexed::At(at),
        (None, Some(_)) => LastIndexed::Unknown,
        (None, None) => LastIndexed::Never,
    }
}

// ─────────────── GitHub (F-13) ───────────────

/// Qué puede mostrar la vista GitHub según `gh`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhGate {
    Checking,
    /// No se pudo consultar el estado de `gh`.
    Failed,
    Missing,
    SignedOut,
    Ready,
}

impl GhGate {
    /// #278: pestañas, contadores y acciones solo con sesión; si no, un único estado vacío.
    pub fn shows_workspace(self) -> bool {
        self == GhGate::Ready
    }
}

pub fn gh_gate(status: Option<&GhStatusDto>, failed: bool) -> GhGate {
    if failed {
        return GhGate::Failed;
    }
    match status {
        None => GhGate::Checking,
        Some(s) if !s.installed => GhGate::Missing,
        Some(s) if !s.authenticated => GhGate::SignedOut,
        Some(_) => GhGate::Ready,
    }
}

// ─────────────── Hooks (F-29) ───────────────

/// Estado único de un hook en la lista de Hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookStatus {
    /// Sin permiso de ejecución: git lo ignora aunque esté activo.
    NotExecutable,
    Active,
    Disabled,
}

impl HookStatus {
    /// Clase del chip (`hook-state …`).
    pub fn class(self) -> &'static str {
        match self {
            HookStatus::NotExecutable => "hook-state warn",
            HookStatus::Active => "hook-state on",
            HookStatus::Disabled => "hook-state off",
        }
    }
}

/// D11: un solo chip por hook. No ejecutable > Activo > Desactivado.
pub fn hook_status(active: bool, executable: bool) -> HookStatus {
    if !executable {
        HookStatus::NotExecutable
    } else if active {
        HookStatus::Active
    } else {
        HookStatus::Disabled
    }
}

// ─────────────── Identidad (F-37) ───────────────

/// Chip único de la identidad con la que se hará el commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityChip {
    Local,
    Global,
    /// Identidad global que además es el perfil activo: sustituye a «Global».
    ActiveGlobal,
    None,
}

impl IdentityChip {
    /// Variante de `.identity-state`.
    pub fn class(self) -> &'static str {
        match self {
            IdentityChip::Local => "local",
            IdentityChip::Global | IdentityChip::ActiveGlobal => "global",
            IdentityChip::None => "none",
        }
    }
}

/// D11: «Global» y «Activo (global)» dicen lo mismo; se muestra solo uno.
pub fn identity_chip(scope: IdentityScope, active_profile: bool) -> IdentityChip {
    match scope {
        IdentityScope::Local => IdentityChip::Local,
        IdentityScope::Global if active_profile => IdentityChip::ActiveGlobal,
        IdentityScope::Global => IdentityChip::Global,
        IdentityScope::None => IdentityChip::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(state: SubmoduleStateDto) -> SubmoduleDto {
        SubmoduleDto {
            name: "vendor/lib".into(),
            path: "vendor/lib".into(),
            url: None,
            expected_commit: None,
            current_commit: None,
            state,
            branch: None,
            ahead: None,
            behind: None,
            depth: 0,
            dirty: false,
        }
    }

    #[test]
    fn issue_278_submodulo_con_commits_nuevos_no_esta_al_dia() {
        let mut s = sub(SubmoduleStateDto::UpToDate);
        s.ahead = Some(0);
        s.behind = Some(2);
        assert_eq!(submodule_status(&s), SubmoduleStatus::UpdateAvailable);
        assert_eq!(submodule_status(&s).tone(), Tone::Warn);
        s.behind = Some(0);
        assert_eq!(submodule_status(&s), SubmoduleStatus::UpToDate);
    }

    #[test]
    fn issue_278_submodulo_prioriza_lo_mas_urgente() {
        let mut s = sub(SubmoduleStateDto::UpToDate);
        s.dirty = true;
        s.behind = Some(3);
        assert_eq!(submodule_status(&s), SubmoduleStatus::LocalChanges);
        assert_eq!(
            submodule_status(&sub(SubmoduleStateDto::Modified)),
            SubmoduleStatus::LocalChanges
        );
        let mut c = sub(SubmoduleStateDto::Conflict);
        c.dirty = true;
        assert_eq!(submodule_status(&c), SubmoduleStatus::Conflict);
        assert_eq!(
            submodule_status(&sub(SubmoduleStateDto::Uninitialized)),
            SubmoduleStatus::Uninitialized
        );
        let mut d = sub(SubmoduleStateDto::CommitDiffers);
        d.behind = Some(1);
        assert_eq!(submodule_status(&d), SubmoduleStatus::CommitDiffers);
    }

    #[test]
    fn issue_278_seguimiento_oculta_los_ceros() {
        let mut s = sub(SubmoduleStateDto::UpToDate);
        assert_eq!(tracking_label(&s, false), None);
        s.ahead = Some(0);
        s.behind = Some(0);
        assert_eq!(tracking_label(&s, false), None);
        s.behind = Some(2);
        assert_eq!(tracking_label(&s, false).as_deref(), Some("↓2"));
        // Con «Ver 2 commits nuevos» en la fila, el ↓ no se repite.
        assert_eq!(tracking_label(&s, true), None);
        s.ahead = Some(1);
        assert_eq!(tracking_label(&s, false).as_deref(), Some("↑1 ↓2"));
        assert_eq!(tracking_label(&s, true).as_deref(), Some("↑1"));
    }

    fn memory() -> MemoryStatusDto {
        MemoryStatusDto {
            enabled: true,
            indexed_rev: Some("abc1234".into()),
            head_rev: Some("abc1234".into()),
            last_indexed_at: Some("2026-12-08T09:30:00Z".into()),
            ..Default::default()
        }
    }

    #[test]
    fn issue_278_memoria_tiene_un_unico_estado() {
        let s = memory();
        assert_eq!(memory_state(&s), MemoryState::Indexed(Freshness::UpToDate));
        assert_eq!(memory_state(&s).tone(), Tone::Ok);

        let stale_and_dirty = MemoryStatusDto {
            stale: true,
            dirty: true,
            ..memory()
        };
        assert_eq!(
            memory_state(&stale_and_dirty),
            MemoryState::Indexed(Freshness::Stale)
        );
        let dirty = MemoryStatusDto {
            dirty: true,
            ..memory()
        };
        assert_eq!(
            memory_state(&dirty),
            MemoryState::Indexed(Freshness::Unindexed)
        );

        let never = MemoryStatusDto {
            indexed_rev: None,
            last_indexed_at: None,
            ..memory()
        };
        assert_eq!(memory_state(&never), MemoryState::NotIndexed);
        assert_eq!(memory_state(&never).tone(), Tone::Neutral);

        let running = MemoryStatusDto {
            running: true,
            phase: MemoryPhaseDto::Extracting,
            ..memory()
        };
        assert_eq!(memory_state(&running), MemoryState::Indexing);

        let paused = MemoryStatusDto {
            phase: MemoryPhaseDto::Paused,
            ..memory()
        };
        assert_eq!(memory_state(&paused), MemoryState::Paused);

        let error = MemoryStatusDto {
            phase: MemoryPhaseDto::Error,
            running: true,
            ..memory()
        };
        assert_eq!(memory_state(&error), MemoryState::Error);

        let off = MemoryStatusDto {
            enabled: false,
            ..memory()
        };
        assert_eq!(memory_state(&off), MemoryState::Disabled);
    }

    #[test]
    fn issue_278_ultima_indexacion_coherente_con_el_indice() {
        let s = memory();
        assert_eq!(last_indexed(&s), LastIndexed::At("2026-12-08T09:30:00Z"));
        // Con índice pero sin fecha no se dice «Nunca».
        let unknown = MemoryStatusDto {
            last_indexed_at: None,
            ..memory()
        };
        assert_eq!(last_indexed(&unknown), LastIndexed::Unknown);
        let never = MemoryStatusDto {
            indexed_rev: None,
            last_indexed_at: None,
            ..memory()
        };
        assert_eq!(last_indexed(&never), LastIndexed::Never);
    }

    #[test]
    fn issue_278_frescura_del_repo_map() {
        assert_eq!(freshness(false, false), Freshness::UpToDate);
        assert_eq!(freshness(false, true), Freshness::Unindexed);
        assert_eq!(freshness(true, true), Freshness::Stale);
    }

    #[test]
    fn issue_278_github_sin_sesion_no_muestra_el_espacio_de_trabajo() {
        assert_eq!(gh_gate(None, false), GhGate::Checking);
        assert_eq!(gh_gate(None, true), GhGate::Failed);
        let missing = GhStatusDto::default();
        assert_eq!(gh_gate(Some(&missing), false), GhGate::Missing);
        let signed_out = GhStatusDto {
            installed: true,
            ..Default::default()
        };
        assert_eq!(gh_gate(Some(&signed_out), false), GhGate::SignedOut);
        assert!(!gh_gate(Some(&signed_out), false).shows_workspace());
        let ready = GhStatusDto {
            installed: true,
            authenticated: true,
            ..Default::default()
        };
        assert_eq!(gh_gate(Some(&ready), false), GhGate::Ready);
        assert!(gh_gate(Some(&ready), false).shows_workspace());
        assert!(!GhGate::Checking.shows_workspace());
        assert!(!GhGate::Failed.shows_workspace());
    }

    #[test]
    fn issue_278_tono_a_clase_de_chip() {
        assert_eq!(Tone::Ok.pill_class(), "health-pill ok");
        assert_eq!(Tone::Warn.pill_class(), "health-pill warn");
        assert_eq!(Tone::Neutral.pill_class(), "health-pill");
    }

    #[test]
    fn d11_hook_muestra_un_unico_chip() {
        assert_eq!(hook_status(true, false), HookStatus::NotExecutable);
        assert_eq!(hook_status(false, false), HookStatus::NotExecutable);
        assert_eq!(hook_status(true, true), HookStatus::Active);
        assert_eq!(hook_status(false, true), HookStatus::Disabled);
        assert_eq!(HookStatus::NotExecutable.class(), "hook-state warn");
        assert_eq!(HookStatus::Active.class(), "hook-state on");
        assert_eq!(HookStatus::Disabled.class(), "hook-state off");
    }

    #[test]
    fn d11_identidad_sin_chips_duplicados() {
        assert_eq!(
            identity_chip(IdentityScope::Global, true),
            IdentityChip::ActiveGlobal
        );
        assert_eq!(
            identity_chip(IdentityScope::Global, false),
            IdentityChip::Global
        );
        assert_eq!(
            identity_chip(IdentityScope::Local, true),
            IdentityChip::Local
        );
        assert_eq!(identity_chip(IdentityScope::None, true), IdentityChip::None);
        assert_eq!(IdentityChip::ActiveGlobal.class(), "global");
        assert_eq!(IdentityChip::Local.class(), "local");
        assert_eq!(IdentityChip::None.class(), "none");
    }
}
