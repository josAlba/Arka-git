//! Estado global de la interfaz (equivalente al store zustand del renderer original).

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

use arka_contract::{
    AiProviderKind, ChatAttachmentDto, DEFAULT_AUTO_FETCH_MINUTES, DEFAULT_GRAVATAR_ENABLED,
    DEFAULT_NOTIFICATIONS_ENABLED, DEFAULT_SIGNATURE_BADGES, ErrorDto, HistoryFilterDto,
    HookFailureDto, ProjectSnapshotDto, ReviewTargetDto, SyntaxTheme, WorkspaceSnapshot,
};
use leptos::prelude::*;

use crate::autofetch::FetchState;
use crate::format::basename;
use crate::i18n::tp;
use crate::ipc::call;
use crate::panels::{self, PanelSpec};
use crate::session_state::{
    ActiveTab, MAX_TERMINALS_PER_REPO, RepoSession, SESSION_KEY, SESSION_VERSION, SessionState,
    TerminalSession, clamp_draft, sanitize_scroll,
};
use crate::util::spawn;

const TABS_KEY: &str = "arka.tabs";

/// F-19.7: como máximo se consultan 4 snapshots a la vez (4 procesos git como mucho).
pub const MAX_SNAPSHOT_REQUESTS: u8 = 4;

/// Pestaña activa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Active {
    Projects,
    Settings,
    Repo(String),
}

/// Sección de la pantalla de Inicio (barra lateral del dashboard).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeSection {
    Dashboard,
    Repositories,
    PullRequests,
    Issues,
    /// F-24: conexiones SSH y repositorios remotos.
    Ssh,
}

pub use crate::repo_view::{RepoView, ViewContext, fallback_view};

/// F-30: refs que la barra lateral o la paleta piden comparar (`None` = la por defecto).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompareRequest {
    pub base: Option<String>,
    pub compared: Option<String>,
}

/// F-53: órdenes que la paleta envía a la pantalla del repositorio.
///
/// La paleta no reimplementa fetch/pull/push ni los wizards: solo publica la intención y
/// `RepoScreen` la ejecuta con el mismo código que sus botones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoCommand {
    Fetch,
    Pull,
    Push,
    NewBranch,
    Stash,
    StashPop,
    Optimize,
    /// F-25.2: abre el wizard de «Deshacer la última acción».
    Undo,
    /// F-08: ofrece el wizard de force push cuando se rechaza un push lanzado fuera de la barra.
    ForcePush,
    /// #375: abre el editor de reglas de ignorado (F-27.3) desde cualquier vista.
    IgnoreRules,
}

/// F-11 (#372): vista central del historial de un archivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileHistoryTarget {
    /// Worktree cuyo historial se consulta.
    pub repo: String,
    pub path: String,
}

/// F-12.9: mensaje de commit propuesto por el asistente y pendiente de aplicar al formulario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitDraft {
    pub summary: String,
    pub body: String,
}

/// F-12.9: título y cuerpo propuestos para una PR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrDraft {
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

impl ToastKind {
    pub fn class(self) -> &'static str {
        match self {
            ToastKind::Info => "info",
            ToastKind::Success => "success",
            ToastKind::Error => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub id: u64,
    pub kind: ToastKind,
    pub title: String,
    pub message: Option<String>,
    /// F-25.6: enlace opcional del aviso (abre una vista de un repositorio).
    pub action: Option<ToastAction>,
}

/// F-25.6: enlace de un aviso no bloqueante hacia una vista del repositorio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastAction {
    pub label: String,
    pub repo: String,
    pub view: RepoView,
}

/// Estado por repositorio, vivo mientras la app (no ligado al ciclo de vida de la pantalla).
#[derive(Clone)]
struct RepoArc {
    view: ArcRwSignal<RepoView>,
    filter: ArcRwSignal<HistoryFilterDto>,
    /// #84: panel de filtros del Historial visible (por repositorio, solo durante la sesión).
    filter_open: ArcRwSignal<bool>,
    selected: ArcRwSignal<Option<String>>,
    /// #156: petición de revelar un commit y abrir su detalle (clic en rama).
    reveal_tick: ArcRwSignal<u32>,
    /// #156: última petición de revelar ya atendida por el grafo (sobrevive a remontarlo).
    reveal_seen: ArcRwSignal<u32>,
    tick: ArcRwSignal<u32>,
    /// #332: refresco ligero (foco de ventana): estado y ramas, sin recargar el Historial.
    status_tick: ArcRwSignal<u32>,
    /// Worktree activo de la pestaña (`None` = el principal del repositorio).
    worktree: ArcRwSignal<Option<String>>,
    /// Color estable del worktree activo (F-16.6); `None` mientras carga.
    worktree_color: ArcRwSignal<Option<u8>>,
    /// #382: color de carril de cada rama local en el grafo (para su punto en la barra lateral).
    branch_colors: ArcRwSignal<HashMap<String, u32>>,
    /// F-20.3: aviso para que la vista de commit recargue su identidad tras auto-aplicar una regla.
    identity_tick: ArcRwSignal<u32>,
    /// F-18: pestañas de terminal del repositorio (sobreviven al cambio de vista).
    terminals: ArcRwSignal<Vec<TerminalTab>>,
    terminal_panel_open: ArcRwSignal<bool>,
    /// F-15: panel de auditoría de comandos visible (independiente de la terminal).
    audit_panel_open: ArcRwSignal<bool>,
    /// F-18.3: al cambiar de worktree se filtra por él salvo que el usuario muestre todas.
    terminal_show_all: ArcRwSignal<bool>,
    /// F-18.2: petición de apertura lanzada desde una sub-pestaña de worktree.
    terminal_request: ArcRwSignal<Option<TerminalRequest>>,
    /// F-12.7: panel del asistente abierto (Ctrl/Cmd+I).
    assistant_open: ArcRwSignal<bool>,
    /// F-12.9: propuestas pendientes de aplicar desde el chat.
    commit_draft: ArcRwSignal<Option<CommitDraft>>,
    /// F-04.4: mensaje a medio escribir y *amend* (sobreviven a cambiar de vista o de pestaña).
    commit_summary: ArcRwSignal<String>,
    commit_body: ArcRwSignal<String>,
    commit_amend: ArcRwSignal<bool>,
    pr_draft: ArcRwSignal<Option<PrDraft>>,
    /// F-53: orden enviada desde la paleta y consumida por `RepoScreen`.
    command: ArcRwSignal<Option<RepoCommand>>,
    /// F-53: peticiones que abren diálogos propiedad de componentes concretos.
    create_tag_tick: ArcRwSignal<u32>,
    create_worktree_tick: ArcRwSignal<u32>,
    commit_focus_tick: ArcRwSignal<u32>,
    /// #362: casilla «Push tras commit» del formulario de commit.
    push_after_commit: ArcRwSignal<bool>,
    /// #361: último estado conocido para el punto de la pestaña.
    tab_dot: ArcRwSignal<Option<crate::tab_status::TabDot>>,
    /// F-02.5 (#173): petición de abrir el grafo inmersivo (atajo `G` o paleta).
    graph_focus_tick: ArcRwSignal<u32>,
    /// Última petición ya atendida por el Historial.
    graph_focus_seen: ArcRwSignal<u32>,
    /// #94: archivo (ruta, preparado) que el panel WIP pide mostrar en Cambios.
    changes_focus: ArcRwSignal<Option<(String, bool)>>,
    /// #372: historial de archivo abierto en el área central de esta pestaña.
    file_history: ArcRwSignal<Option<FileHistoryTarget>>,
    /// F-30: comparación pedida desde la barra lateral o la paleta.
    compare_request: ArcRwSignal<Option<CompareRequest>>,
    /// F-30: adjunto que otra vista pide añadir al asistente.
    assistant_attachment: ArcRwSignal<Option<ChatAttachmentDto>>,
    /// #392: hash del commit que «Explicar con IA» pide explicar en el asistente.
    assistant_explain: ArcRwSignal<Option<String>>,
    /// F-33: revisión pedida desde la pestaña GitHub o la barra lateral.
    review_request: ArcRwSignal<Option<ReviewTargetDto>>,
    /// F-08.1: último fetch (manual o automático) para el indicador y el temporizador.
    fetch_state: ArcRwSignal<FetchState>,
    /// F-08.1: hay un fetch/pull/push en curso; el fetch automático espera.
    network_busy: ArcRwSignal<bool>,
    /// F-42.5: conversación abierta en el asistente (se restaura al relanzar).
    assistant_conversation: ArcRwSignal<Option<String>>,
    /// F-42.5: terminales de la sesión anterior pendientes de reabrir (cwd + shell nuevo).
    restore_terminals: ArcRwSignal<Vec<TerminalRequest>>,
    /// F-42.6: desplazamiento del Historial.
    history_scroll: ArcRwSignal<f64>,
    /// F-42.7: texto sin enviar del asistente.
    assistant_draft: ArcRwSignal<String>,
    /// F-12.10: conversación guardada con una respuesta que llegó sin el panel montado.
    assistant_late_reply: ArcRwSignal<Option<String>>,
}

impl RepoArc {
    fn new() -> Self {
        Self {
            view: ArcRwSignal::new(RepoView::Graph),
            filter: ArcRwSignal::new(HistoryFilterDto::default()),
            filter_open: ArcRwSignal::new(false),
            selected: ArcRwSignal::new(None),
            reveal_tick: ArcRwSignal::new(0),
            reveal_seen: ArcRwSignal::new(0),
            tick: ArcRwSignal::new(0),
            status_tick: ArcRwSignal::new(0),
            worktree: ArcRwSignal::new(None),
            worktree_color: ArcRwSignal::new(None),
            branch_colors: ArcRwSignal::new(HashMap::new()),
            identity_tick: ArcRwSignal::new(0),
            terminals: ArcRwSignal::new(Vec::new()),
            terminal_panel_open: ArcRwSignal::new(false),
            audit_panel_open: ArcRwSignal::new(false),
            terminal_show_all: ArcRwSignal::new(false),
            terminal_request: ArcRwSignal::new(None),
            assistant_open: ArcRwSignal::new(false),
            commit_draft: ArcRwSignal::new(None),
            commit_summary: ArcRwSignal::new(String::new()),
            commit_body: ArcRwSignal::new(String::new()),
            commit_amend: ArcRwSignal::new(false),
            pr_draft: ArcRwSignal::new(None),
            command: ArcRwSignal::new(None),
            create_tag_tick: ArcRwSignal::new(0),
            create_worktree_tick: ArcRwSignal::new(0),
            commit_focus_tick: ArcRwSignal::new(0),
            push_after_commit: ArcRwSignal::new(false),
            tab_dot: ArcRwSignal::new(None),
            graph_focus_tick: ArcRwSignal::new(0),
            graph_focus_seen: ArcRwSignal::new(0),
            changes_focus: ArcRwSignal::new(None),
            file_history: ArcRwSignal::new(None),
            compare_request: ArcRwSignal::new(None),
            assistant_attachment: ArcRwSignal::new(None),
            assistant_explain: ArcRwSignal::new(None),
            review_request: ArcRwSignal::new(None),
            fetch_state: ArcRwSignal::new(FetchState::default()),
            network_busy: ArcRwSignal::new(false),
            assistant_conversation: ArcRwSignal::new(None),
            restore_terminals: ArcRwSignal::new(Vec::new()),
            history_scroll: ArcRwSignal::new(0.0),
            assistant_draft: ArcRwSignal::new(String::new()),
            assistant_late_reply: ArcRwSignal::new(None),
        }
    }

    /// F-42.5: aplica lo guardado de la sesión anterior.
    fn restore(&self, saved: &RepoSession) {
        self.view.set(view_from_id(&saved.view));
        self.worktree.set(saved.worktree.clone());
        self.selected.set(saved.selected.clone());
        self.filter.set(saved.filter.clone());
        self.assistant_open.set(saved.assistant_open);
        self.assistant_conversation.set(saved.conversation.clone());
        self.history_scroll.set(saved.history_scroll);
        self.assistant_draft.set(saved.assistant_draft.clone());
        self.terminal_panel_open
            .set(saved.terminal_panel_open && !saved.terminals.is_empty());
        self.restore_terminals.set(
            saved
                .terminals
                .iter()
                .map(|t| TerminalRequest {
                    worktree: t.cwd.clone(),
                    branch: t.branch.clone(),
                    color: t.color,
                })
                .collect(),
        );
    }

    /// F-42.5: estado actual para guardar (lee las señales: el efecto se suscribe a ellas).
    fn session(&self) -> RepoSession {
        RepoSession {
            view: view_id(self.view.get()).to_string(),
            worktree: self.worktree.get(),
            selected: self.selected.get(),
            filter: self.filter.get(),
            assistant_open: self.assistant_open.get(),
            conversation: self.assistant_conversation.get(),
            history_scroll: sanitize_scroll(self.history_scroll.get()),
            assistant_draft: self.assistant_draft.with(|d| clamp_draft(d)),
            terminal_panel_open: self.terminal_panel_open.get(),
            terminals: self.terminals.with(|list| {
                list.iter()
                    .filter(|t| t.alive)
                    .take(MAX_TERMINALS_PER_REPO)
                    .map(|t| TerminalSession {
                        cwd: t.worktree.clone(),
                        branch: t.branch.clone(),
                        color: t.color,
                    })
                    .collect()
            }),
        }
    }
}

/// F-42.5: id estable de cada vista en el estado guardado.
fn view_id(view: RepoView) -> &'static str {
    match view {
        RepoView::Graph => "graph",
        RepoView::Changes => "changes",
        RepoView::Activity => "activity",
        RepoView::GitHub => "github",
        RepoView::Memory => "memory",
        RepoView::Engram => "engram",
        RepoView::Health => "health",
        RepoView::Reflog => "reflog",
        RepoView::Submodules => "submodules",
        RepoView::Hooks => "hooks",
        RepoView::Compare => "compare",
        RepoView::Review => "review",
        RepoView::Notes => "notes",
    }
}

/// Una vista desconocida (de otra versión) vuelve al Historial.
fn view_from_id(id: &str) -> RepoView {
    match id {
        "changes" => RepoView::Changes,
        "activity" => RepoView::Activity,
        "github" => RepoView::GitHub,
        "memory" => RepoView::Memory,
        "engram" => RepoView::Engram,
        "health" => RepoView::Health,
        "reflog" => RepoView::Reflog,
        "submodules" => RepoView::Submodules,
        "hooks" => RepoView::Hooks,
        "compare" => RepoView::Compare,
        "review" => RepoView::Review,
        "notes" => RepoView::Notes,
        _ => RepoView::Graph,
    }
}

/// F-18.1: pestaña de terminal ligada a un worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalTab {
    /// Id local de la pestaña y de xterm (los eventos llegan antes que el id del backend).
    pub id: String,
    /// Id de la sesión PTY en Rust; `None` mientras se abre.
    pub session_id: Option<String>,
    /// Ruta del worktree (también el `cwd`).
    pub worktree: String,
    /// Rama visible en la pestaña.
    pub branch: String,
    /// Nombre del shell (`zsh`, `powershell.exe`…).
    pub shell: String,
    /// Índice de color F-16.6.
    pub color: u8,
    pub alive: bool,
    pub exit_code: Option<u32>,
}

impl TerminalTab {
    pub fn title(&self) -> String {
        crate::format::terminal_title(&self.branch, &self.shell)
    }
}

/// F-18.2: petición de abrir una terminal en un worktree concreto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalRequest {
    pub worktree: String,
    pub branch: String,
    pub color: u8,
}

/// Señales de un repositorio para usar dentro de un componente.
#[derive(Clone, Copy)]
pub struct RepoState {
    pub view: RwSignal<RepoView>,
    pub filter: RwSignal<HistoryFilterDto>,
    /// #84: el panel de filtros del Historial está desplegado.
    pub filter_open: RwSignal<bool>,
    pub selected: RwSignal<Option<String>>,
    /// #156: se incrementa al pedir «revelar este commit» desde la barra lateral.
    pub reveal_tick: RwSignal<u32>,
    pub tick: RwSignal<u32>,
    /// #332: refresco ligero (estado, ramas, stashes y tags); el Historial no lo escucha.
    pub status_tick: RwSignal<u32>,
    pub worktree: RwSignal<Option<String>>,
    pub worktree_color: RwSignal<Option<u8>>,
    pub branch_colors: RwSignal<HashMap<String, u32>>,
}

/// F-19.7: último snapshot de una tarjeta + estado de la consulta.
///
/// Las señales viven en el `Store` (no en el componente) para conservar el último estado al
/// desplazarse o volver a Proyectos, evitando parpadeos.
#[derive(Clone)]
struct SnapshotCell {
    value: ArcRwSignal<Option<ProjectSnapshotDto>>,
    loading: ArcRwSignal<bool>,
    loaded_tick: ArcRwSignal<u32>,
}

impl SnapshotCell {
    fn new() -> Self {
        Self {
            value: ArcRwSignal::new(None),
            loading: ArcRwSignal::new(false),
            loaded_tick: ArcRwSignal::new(0),
        }
    }
}

/// F-29.2: panel de detalle de un hook que hizo fallar una operación.
#[derive(Clone)]
pub struct HookFailureView {
    /// Operación que falló (título del aviso, p. ej. «No se pudo crear el commit»).
    pub title: String,
    pub failure: HookFailureDto,
    /// «Reintentar» repite la misma operación (nunca salta el hook).
    pub retry: Option<Callback<()>>,
}

#[derive(Clone, Copy)]
pub struct Store {
    pub open_repos: RwSignal<Vec<String>>,
    pub active: RwSignal<Active>,
    pub toasts: RwSignal<Vec<Toast>>,
    pub ai_wizard_open: RwSignal<bool>,
    /// F-12.1: proveedor que se edita con el asistente (`None` = conectar uno).
    pub ai_wizard_edit: RwSignal<Option<AiProviderKind>>,
    /// F-53: paleta de comandos (`Ctrl/Cmd+K`) y ayuda de atajos.
    pub palette_open: RwSignal<bool>,
    pub shortcuts_open: RwSignal<bool>,
    /// #361: flujo global «Añadir repositorio» (`None` = cerrado) y carpeta inicial del init.
    pub add_repo: RwSignal<Option<crate::add_repo_flow::AddRepoStep>>,
    pub add_repo_dir: RwSignal<Option<String>>,
    /// #361: se incrementa al terminar el flujo para que Inicio recargue los recientes.
    pub recents_tick: RwSignal<u32>,
    /// #90: avatares de Gravatar (opt-in). Se carga al arrancar y se actualiza desde Ajustes.
    pub gravatar_enabled: RwSignal<bool>,
    /// F-08.1: minutos entre fetch automáticos (`0` = desactivado). Se carga al arrancar y lo
    /// actualiza Ajustes; el temporizador del repositorio se rearma al cambiar.
    pub auto_fetch_minutes: RwSignal<u32>,
    /// F-28: notificaciones del sistema activas.
    pub notifications_enabled: RwSignal<bool>,
    /// F-33.9 (#394): tema de resaltado de sintaxis (se aplica al instante en toda la UI).
    pub syntax_theme: RwSignal<SyntaxTheme>,
    /// F-31: badges de firma en el Historial.
    pub signature_badges: RwSignal<bool>,
    /// Sección destino al abrir Ajustes desde un acceso directo (perfil, IA…).
    pub settings_target: RwSignal<Option<String>>,
    /// #173: barra lateral de ramas y panel de detalle (visibles y anchos, en localStorage).
    pub sidebar_open: RwSignal<bool>,
    pub sidebar_width: RwSignal<u32>,
    pub detail_open: RwSignal<bool>,
    pub detail_width: RwSignal<u32>,
    /// Ancho del panel del asistente (su visibilidad es por repositorio).
    pub assistant_width: RwSignal<u32>,
    /// Sección visible en Inicio (se conserva al cambiar de pestaña).
    pub home_section: RwSignal<HomeSection>,
    /// F-24.5: repositorio remoto seleccionado en «Remotos SSH» (con su panel de terminal).
    pub ssh_selected: RwSignal<Option<crate::ssh::RemoteTarget>>,
    /// F-29.2: hook que acaba de hacer fallar una operación (panel de detalle).
    pub hook_failure: RwSignal<Option<HookFailureView>>,
    /// F-42: la ventana está oculta en la bandeja (el fetch automático no se pausa).
    pub hidden_to_tray: RwSignal<bool>,
    /// F-42.3: «Salir» pedido con N operaciones en curso: diálogo de confirmación.
    pub quit_confirm: RwSignal<Option<u32>>,
    /// #400: borrados de worktree en curso o recién terminados (wizard y footer).
    pub worktree_removals: RwSignal<crate::worktree_removal::Removals>,
    /// #400: reloj común (ms) de los cronómetros de borrado.
    pub removal_now: RwSignal<f64>,
    /// #400: borrado cuyo detalle se ha reabierto desde el footer.
    pub removal_detail: RwSignal<Option<u64>>,
    /// F-19.5: se incrementa para pedir un refresco de los snapshots visibles.
    project_tick: RwSignal<u32>,
    repos: StoredValue<HashMap<String, RepoArc>>,
    snapshots: StoredValue<HashMap<String, SnapshotCell>>,
    snapshot_queue: StoredValue<VecDeque<String>>,
    snapshot_running: StoredValue<u8>,
    toast_seq: StoredValue<u64>,
    terminal_seq: StoredValue<u64>,
}

pub(crate) fn storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}

fn load_tabs() -> Vec<String> {
    storage()
        .and_then(|s| s.get_item(TABS_KEY).ok().flatten())
        .and_then(|raw| js_sys::JSON::parse(&raw).ok())
        .and_then(|v| serde_wasm_bindgen::from_value::<Vec<String>>(v).ok())
        .unwrap_or_default()
}

fn persist_tabs(tabs: &[String]) {
    let Some(s) = storage() else { return };
    let json = serde_wasm_bindgen::to_value(tabs)
        .ok()
        .and_then(|v| js_sys::JSON::stringify(&v).ok())
        .and_then(|j| j.as_string());
    if let Some(json) = json {
        let _ = s.set_item(TABS_KEY, &json);
    }
}

fn load_session() -> SessionState {
    let raw = storage().and_then(|s| s.get_item(SESSION_KEY).ok().flatten());
    SessionState::parse(raw.as_deref())
}

fn load_width(spec: &PanelSpec) -> u32 {
    let raw = storage().and_then(|s| s.get_item(&spec.width_key()).ok().flatten());
    spec.parse_width(raw.as_deref())
}

fn load_open(spec: &PanelSpec) -> bool {
    let raw = storage().and_then(|s| s.get_item(&spec.open_key()).ok().flatten());
    PanelSpec::parse_open(raw.as_deref())
}

pub(crate) fn load_pref(key: &str) -> Option<String> {
    storage()?.get_item(key).ok().flatten()
}

pub(crate) fn save_pref(key: &str, value: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(key, value);
    }
}

impl Store {
    /// #370: última elección de «Crear en un worktree nuevo» para `repo`.
    pub fn branch_in_worktree_pref(&self, repo: &str) -> bool {
        let key = crate::branch_worktree::pref_key(repo);
        let raw = storage().and_then(|s| s.get_item(&key).ok().flatten());
        crate::branch_worktree::parse_pref(raw.as_deref())
    }

    pub fn set_branch_in_worktree_pref(&self, repo: &str, value: bool) {
        save_pref(&crate::branch_worktree::pref_key(repo), &value.to_string());
    }

    /// #173: muestra u oculta la barra lateral de ramas.
    pub fn set_sidebar_open(&self, open: bool) {
        self.sidebar_open.set(open);
        save_pref(&panels::SIDEBAR.open_key(), &open.to_string());
    }

    pub fn set_sidebar_width(&self, w: u32) {
        let w = panels::SIDEBAR.clamp(f64::from(w));
        self.sidebar_width.set(w);
        save_pref(&panels::SIDEBAR.width_key(), &w.to_string());
    }

    /// #173: muestra u oculta el panel de detalle del commit.
    pub fn set_detail_open(&self, open: bool) {
        self.detail_open.set(open);
        save_pref(&panels::DETAIL.open_key(), &open.to_string());
    }

    pub fn set_detail_width(&self, w: u32) {
        let w = panels::DETAIL.clamp(f64::from(w));
        self.detail_width.set(w);
        save_pref(&panels::DETAIL.width_key(), &w.to_string());
    }

    pub fn set_assistant_width(&self, w: u32) {
        let w = panels::ASSISTANT.clamp(f64::from(w));
        self.assistant_width.set(w);
        save_pref(&panels::ASSISTANT.width_key(), &w.to_string());
    }

    pub fn new() -> Self {
        let saved = load_tabs();
        // F-42.5: vista, worktree, asistente y terminales de cada pestaña al relanzar.
        let session = load_session();
        let repos = saved
            .iter()
            .map(|p| {
                let arc = RepoArc::new();
                if let Some(repo) = session.repos.get(p) {
                    arc.restore(repo);
                }
                (p.clone(), arc)
            })
            .collect();
        let active = match session.restored_active(&saved) {
            ActiveTab::Projects => Active::Projects,
            ActiveTab::Settings => Active::Settings,
            ActiveTab::Repo(path) => Active::Repo(path),
        };
        Self {
            open_repos: RwSignal::new(saved),
            active: RwSignal::new(active),
            toasts: RwSignal::new(Vec::new()),
            ai_wizard_open: RwSignal::new(false),
            ai_wizard_edit: RwSignal::new(None),
            palette_open: RwSignal::new(false),
            shortcuts_open: RwSignal::new(false),
            add_repo: RwSignal::new(None),
            add_repo_dir: RwSignal::new(None),
            recents_tick: RwSignal::new(0),
            gravatar_enabled: RwSignal::new(DEFAULT_GRAVATAR_ENABLED),
            auto_fetch_minutes: RwSignal::new(DEFAULT_AUTO_FETCH_MINUTES),
            notifications_enabled: RwSignal::new(DEFAULT_NOTIFICATIONS_ENABLED),
            syntax_theme: RwSignal::new(SyntaxTheme::Follow),
            signature_badges: RwSignal::new(DEFAULT_SIGNATURE_BADGES),
            settings_target: RwSignal::new(None),
            sidebar_open: RwSignal::new(load_open(&panels::SIDEBAR)),
            sidebar_width: RwSignal::new(load_width(&panels::SIDEBAR)),
            detail_open: RwSignal::new(load_open(&panels::DETAIL)),
            detail_width: RwSignal::new(load_width(&panels::DETAIL)),
            assistant_width: RwSignal::new(load_width(&panels::ASSISTANT)),
            home_section: RwSignal::new(HomeSection::Dashboard),
            ssh_selected: RwSignal::new(None),
            hook_failure: RwSignal::new(None),
            hidden_to_tray: RwSignal::new(false),
            quit_confirm: RwSignal::new(None),
            worktree_removals: RwSignal::new(Default::default()),
            removal_now: RwSignal::new(js_sys::Date::now()),
            removal_detail: RwSignal::new(None),
            project_tick: RwSignal::new(0),
            repos: StoredValue::new(repos),
            snapshots: StoredValue::new(HashMap::new()),
            snapshot_queue: StoredValue::new(VecDeque::new()),
            snapshot_running: StoredValue::new(0),
            toast_seq: StoredValue::new(0),
            terminal_seq: StoredValue::new(0),
        }
    }

    /// F-42.5: estado de la sesión a guardar. Se llama desde un efecto: lee (y sigue) las
    /// señales de las pestañas abiertas.
    pub fn session_state(&self) -> SessionState {
        let tabs = self.open_repos.get();
        let active = match self.active.get() {
            Active::Projects => ActiveTab::Projects,
            Active::Settings => ActiveTab::Settings,
            Active::Repo(path) => ActiveTab::Repo(path),
        };
        let repos = tabs
            .iter()
            .map(|path| (path.clone(), self.arc(path).session()))
            .collect();
        SessionState {
            version: SESSION_VERSION,
            active,
            repos,
        }
    }

    /// F-42.5: guarda el estado de la sesión en `localStorage`.
    pub fn persist_session(state: &SessionState) {
        save_pref(SESSION_KEY, &state.to_json());
    }

    /// F-42.5: conversación del asistente abierta en el repositorio.
    pub fn assistant_conversation(&self, repo: &str) -> RwSignal<Option<String>> {
        RwSignal::from(self.arc(repo).assistant_conversation)
    }

    /// F-42.6: desplazamiento del Historial del repositorio.
    pub fn history_scroll(&self, repo: &str) -> RwSignal<f64> {
        RwSignal::from(self.arc(repo).history_scroll)
    }

    /// F-42.7: borrador del asistente del repositorio.
    pub fn assistant_draft(&self, repo: &str) -> RwSignal<String> {
        RwSignal::from(self.arc(repo).assistant_draft)
    }

    /// F-12.10: aviso de que la conversación guardada tiene una respuesta que el panel no vio.
    pub fn assistant_late_reply(&self, repo: &str) -> RwSignal<Option<String>> {
        RwSignal::from(self.arc(repo).assistant_late_reply)
    }

    /// F-12.10: la respuesta llegó sin panel: se abrirá al volver. Nada si el repositorio se cerró.
    pub fn deliver_late_reply(&self, repo: &str, conversation: String) {
        if let Some(r) = self.repos.with_value(|m| m.get(repo).cloned()) {
            r.assistant_conversation.set(Some(conversation.clone()));
            r.assistant_late_reply.set(Some(conversation));
        }
    }

    /// F-42.7: devuelve al borrador una pregunta que falló sin panel, si no hay otra escrita.
    pub fn restore_question(&self, repo: &str, question: String) {
        if let Some(r) = self.repos.with_value(|m| m.get(repo).cloned())
            && r.assistant_draft.with_untracked(String::is_empty)
        {
            r.assistant_draft.set(question);
        }
    }

    /// F-42.5: terminales de la sesión anterior pendientes de reabrir (se vacía al leerla).
    pub fn restore_terminals(&self, repo: &str) -> RwSignal<Vec<TerminalRequest>> {
        RwSignal::from(self.arc(repo).restore_terminals)
    }

    /// Store del contexto (lo provee `App`).
    pub fn get() -> Self {
        expect_context::<Store>()
    }

    /// #90: refleja el ajuste de Gravatar en los avatares sin esperar a recargar Ajustes.
    pub fn set_gravatar_enabled(&self, enabled: bool) {
        self.gravatar_enabled.set(enabled);
    }

    /// F-08.1: último fetch del repositorio (o worktree) para el indicador de la barra.
    pub fn fetch_state(&self, path: &str) -> RwSignal<FetchState> {
        RwSignal::from(self.arc(path).fetch_state)
    }

    /// F-08.1: marca el inicio de una operación de red; `false` si ya había otra en curso.
    pub fn begin_network(&self, path: &str) -> bool {
        let busy = self.arc(path).network_busy;
        if busy.get_untracked() {
            return false;
        }
        busy.set(true);
        true
    }

    pub fn end_network(&self, path: &str) {
        self.arc(path).network_busy.try_set(false);
    }

    /// F-08.1: ocupación de red como señal, para deshabilitar los botones de la barra.
    pub fn network_busy_signal(&self, path: &str) -> RwSignal<bool> {
        RwSignal::from(self.arc(path).network_busy)
    }

    /// ¿Está a la vista `path` (el repositorio o uno de sus worktrees) en la pestaña `tab`?
    pub fn is_showing(&self, tab: &str, path: &str) -> bool {
        self.active.get_untracked() == Active::Repo(tab.to_string())
            && crate::active_worktree::active_repo(
                tab,
                self.arc(tab).worktree.get_untracked().as_deref(),
            ) == path
    }

    pub fn network_busy(&self, path: &str) -> bool {
        self.arc(path).network_busy.get_untracked()
    }

    fn arc(&self, path: &str) -> RepoArc {
        if let Some(r) = self.repos.with_value(|m| m.get(path).cloned()) {
            return r;
        }
        let r = RepoArc::new();
        self.repos.update_value(|m| {
            m.insert(path.to_string(), r.clone());
        });
        r
    }

    /// Señales del repositorio para el componente actual.
    pub fn repo(&self, path: &str) -> RepoState {
        let r = self.arc(path);
        RepoState {
            view: RwSignal::from(r.view),
            filter: RwSignal::from(r.filter),
            filter_open: RwSignal::from(r.filter_open),
            selected: RwSignal::from(r.selected),
            reveal_tick: RwSignal::from(r.reveal_tick),
            tick: RwSignal::from(r.tick),
            status_tick: RwSignal::from(r.status_tick),
            worktree: RwSignal::from(r.worktree),
            worktree_color: RwSignal::from(r.worktree_color),
            branch_colors: RwSignal::from(r.branch_colors),
        }
    }

    /// Color del worktree activo de una pestaña, para la barra de estado (F-16.6).
    pub fn worktree_color(&self, path: &str) -> RwSignal<Option<u8>> {
        RwSignal::from(self.arc(path).worktree_color)
    }

    pub fn open_repo(&self, path: &str) {
        self.arc(path);
        self.open_repos.update(|tabs| {
            if !tabs.iter().any(|p| p == path) {
                tabs.push(path.to_string());
            }
            persist_tabs(tabs);
        });
        self.active.set(Active::Repo(path.to_string()));
    }

    pub fn close_repo(&self, path: &str) {
        // Antes de soltar el estado: después ya no se sabría qué sesiones cerrar.
        let closed = self.close_terminals(path);
        if closed > 0 {
            self.toast(
                ToastKind::Info,
                tp("terminal.closed_one", "terminal.closed_many", closed),
                Some(basename(path).to_string()),
            );
        }
        // #338: libera el estado de la pestaña y su snapshot (la tarjeta lo vuelve a pedir
        // al verse, ya con el estado posterior al trabajo en el repositorio).
        self.repos.update_value(|m| {
            m.remove(path);
        });
        self.snapshots.update_value(|m| {
            m.remove(path);
        });
        let mut remaining = Vec::new();
        self.open_repos.update(|tabs| {
            tabs.retain(|p| p != path);
            persist_tabs(tabs);
            remaining.clone_from(tabs);
        });
        if self.active.get_untracked() == Active::Repo(path.to_string()) {
            self.active.set(
                remaining
                    .last()
                    .map_or(Active::Projects, |p| Active::Repo(p.clone())),
            );
        }
    }

    /// Abre (o enfoca) un repositorio con el panel de terminal integrado desplegado.
    pub fn open_repo_terminal(&self, path: &str) {
        self.open_repo(path);
        self.arc(path).terminal_panel_open.set(true);
    }

    /// F-24.5: va a «Remotos SSH», selecciona el repositorio remoto y abre una terminal en él.
    pub fn open_remote_terminal(&self, target: crate::ssh::RemoteTarget, name: &str) {
        let key = target.key();
        self.arc(&key).terminal_panel_open.set(true);
        self.arc(&key).terminal_request.set(Some(TerminalRequest {
            worktree: target.path.clone(),
            branch: name.to_string(),
            color: 0,
        }));
        self.ssh_selected.set(Some(target));
        self.home_section.set(HomeSection::Ssh);
        self.active.set(Active::Projects);
    }

    /// Abre un repositorio directamente en una vista concreta.
    pub fn open_repo_view(&self, path: &str, view: RepoView) {
        self.open_repo(path);
        self.set_view(path, view);
    }

    pub fn set_active(&self, active: Active) {
        self.active.set(active);
    }

    /// Abre Ajustes en una sección concreta (`general`, `terminal`, `ai`, `profiles`).
    pub fn open_settings(&self, section: &str) {
        self.settings_target.set(Some(section.to_string()));
        self.active.set(Active::Settings);
    }

    pub fn set_view(&self, path: &str, view: RepoView) {
        self.arc(path).view.set(view);
    }

    pub fn set_filter(&self, path: &str, filter: HistoryFilterDto) {
        self.arc(path).filter.set(filter);
    }

    pub fn select_commit(&self, path: &str, hash: Option<String>) {
        self.arc(path).selected.set(hash);
    }

    /// #156: quita el filtro de ramas si dejaría fuera a `branch` (el resto se conserva).
    pub fn unfilter_branch(&self, path: &str, branch: &str) {
        let filter = self.arc(path).filter;
        if filter.with_untracked(|f| crate::branch_reveal::filter_hides_branch(f, branch)) {
            filter.update(|f| f.branches.clear());
        }
    }

    /// #156: selecciona el tip de una rama y pide al grafo abrir su detalle.
    pub fn reveal_commit(&self, path: &str, hash: String) {
        let arc = self.arc(path);
        arc.selected.set(Some(hash));
        arc.reveal_tick.update(|t| *t += 1);
    }

    /// #156: última petición de revelar ya atendida (el grafo la usa al montarse).
    pub fn reveal_seen(&self, path: &str) -> u32 {
        self.arc(path).reveal_seen.get_untracked()
    }

    pub fn mark_reveal_seen(&self, path: &str, tick: u32) {
        self.arc(path).reveal_seen.set(tick);
    }

    pub fn refresh(&self, path: &str) {
        self.arc(path).tick.update(|t| *t += 1);
    }

    /// #332: refresco ligero al recuperar el foco: estado y ramas, sin descartar las páginas
    /// ni el scroll del Historial.
    pub fn refresh_status(&self, path: &str) {
        self.arc(path)
            .status_tick
            .update(|t| *t = t.wrapping_add(1));
    }

    /// Cambia el worktree activo de la pestaña del repositorio (F-16.1).
    pub fn set_worktree(&self, path: &str, worktree: Option<String>) {
        self.arc(path).worktree.set(worktree);
    }

    /// Publica el color del worktree activo para la vista y la barra de estado (F-16.6).
    pub fn set_worktree_color(&self, path: &str, color: Option<u8>) {
        self.arc(path).worktree_color.set(color);
    }

    /// F-20.3: señal que cambia cuando se aplica una identidad y las vistas deben recargarla.
    pub fn identity_tick(&self, path: &str) -> RwSignal<u32> {
        RwSignal::from(self.arc(path).identity_tick)
    }

    pub fn touch_identity(&self, path: &str) {
        self.arc(path).identity_tick.update(|n| *n += 1);
    }

    // ───────── Proyectos: snapshots perezosos y limitados (F-19.7) ─────────

    /// Señal reactiva del último snapshot conocido de una ruta (cacheado entre visitas).
    pub fn snapshot_value(&self, path: &str) -> RwSignal<Option<ProjectSnapshotDto>> {
        RwSignal::from(self.snapshot_cell(path).value)
    }

    pub fn snapshot_loading(&self, path: &str) -> RwSignal<bool> {
        RwSignal::from(self.snapshot_cell(path).loading)
    }

    /// Último snapshot sin forzar la consulta; se actualiza solo cuando llega la respuesta.
    pub fn cached_snapshot(&self, path: &str) -> Option<ProjectSnapshotDto> {
        self.snapshot_cell(path).value.get()
    }

    /// Señal que cambia con el refresco manual o automático de F-19.5.
    pub fn project_tick(&self) -> RwSignal<u32> {
        self.project_tick
    }

    /// Pide a las tarjetas visibles que vuelvan a leer su estado (sin borrar la caché).
    pub fn refresh_project_snapshots(&self) {
        self.project_tick.try_update(|t| *t += 1);
    }

    /// Encola el snapshot de una tarjeta si aún no está cargado para el tick actual.
    pub fn ensure_snapshot(&self, path: &str) {
        self.request_snapshot(path, false);
    }

    /// Consulta (o encola) el snapshot respetando el límite global de 4 procesos git.
    pub fn request_snapshot(&self, path: &str, force: bool) {
        let cell = self.snapshot_cell(path);
        if cell.loading.get_untracked() {
            return;
        }
        if self
            .snapshot_queue
            .with_value(|q| q.iter().any(|p| p == path))
        {
            return;
        }
        let tick = self.project_tick.get_untracked();
        if !force
            && cell.value.get_untracked().is_some()
            && cell.loaded_tick.get_untracked() >= tick
        {
            return;
        }
        self.snapshot_queue
            .update_value(|q| q.push_back(path.to_string()));
        self.pump_snapshots();
    }

    fn snapshot_cell(&self, path: &str) -> SnapshotCell {
        if let Some(cell) = self.snapshots.with_value(|m| m.get(path).cloned()) {
            return cell;
        }
        let cell = SnapshotCell::new();
        self.snapshots.update_value(|m| {
            m.insert(path.to_string(), cell.clone());
        });
        cell
    }

    /// Arranca hasta `MAX_SNAPSHOT_REQUESTS` consultas; cada una arranca la siguiente al terminar.
    fn pump_snapshots(&self) {
        while self.snapshot_running.with_value(|n| *n) < MAX_SNAPSHOT_REQUESTS {
            let Some(path) = self.snapshot_queue.with_value(|q| q.front().cloned()) else {
                break;
            };
            self.snapshot_queue.update_value(|q| {
                q.pop_front();
            });
            let cell = self.snapshot_cell(&path);
            let tick = self.project_tick.get_untracked();
            cell.loading.set(true);
            self.snapshot_running.update_value(|n| *n += 1);
            let store = *self;
            spawn(async move {
                if let Ok(snapshot) = call(WorkspaceSnapshot { path }).await {
                    cell.value.try_set(Some(snapshot));
                    cell.loaded_tick.try_set(tick);
                }
                cell.loading.try_set(false);
                store
                    .snapshot_running
                    .update_value(|n| *n = n.saturating_sub(1));
                store.pump_snapshots();
            });
        }
    }

    // ───────── Terminales (F-18) ─────────

    pub fn terminals(&self, repo: &str) -> RwSignal<Vec<TerminalTab>> {
        RwSignal::from(self.arc(repo).terminals)
    }

    /// ¿Sigue abierta la pestaña de terminal? Sin señales de componente: lo preguntan los canales
    /// del PTY, que siguen vivos con el panel desmontado.
    pub fn has_terminal(&self, repo: &str, id: &str) -> bool {
        self.repos
            .with_value(|m| m.get(repo).map(|r| r.terminals.clone()))
            .is_some_and(|list| list.with_untracked(|list| list.iter().any(|t| t.id == id)))
    }

    /// F-18: mata las terminales de un repositorio que se cierra (nadie podría volver a verlas) y
    /// devuelve cuántas seguían vivas.
    fn close_terminals(&self, repo: &str) -> usize {
        let Some(list) = self
            .repos
            .with_value(|m| m.get(repo).map(|r| r.terminals.clone()))
        else {
            return 0;
        };
        let tabs = list.get_untracked();
        list.set(Vec::new());
        let alive = tabs.iter().filter(|tab| tab.alive).count();
        for tab in tabs {
            crate::terminal::dispose(&tab.id);
            spawn(crate::terminal::close(tab.id, tab.session_id));
        }
        alive
    }

    pub fn terminal_panel_open(&self, repo: &str) -> RwSignal<bool> {
        RwSignal::from(self.arc(repo).terminal_panel_open)
    }

    pub fn terminal_show_all(&self, repo: &str) -> RwSignal<bool> {
        RwSignal::from(self.arc(repo).terminal_show_all)
    }

    // ───────── Auditoría de comandos (F-15) ─────────

    pub fn audit_panel_open(&self, repo: &str) -> RwSignal<bool> {
        RwSignal::from(self.arc(repo).audit_panel_open)
    }

    pub fn toggle_audit_panel(&self, repo: &str) {
        self.arc(repo)
            .audit_panel_open
            .update(|open| *open = !*open);
    }

    pub fn terminal_request(&self, repo: &str) -> RwSignal<Option<TerminalRequest>> {
        RwSignal::from(self.arc(repo).terminal_request)
    }

    /// Id local único de pestaña (xterm y eventos).
    pub fn next_terminal_id(&self) -> String {
        let n = self.terminal_seq.with_value(|n| n + 1);
        self.terminal_seq.set_value(n);
        format!("term-{}-{n}", js_sys::Date::now() as u64)
    }

    /// F-18.2: solicita abrir una terminal en la ruta indicada y despliega el panel.
    pub fn request_terminal(&self, repo: &str, request: TerminalRequest) {
        let arc = self.arc(repo);
        arc.terminal_request.set(Some(request));
        arc.terminal_panel_open.set(true);
    }

    pub fn toggle_terminal_panel(&self, repo: &str) {
        let arc = self.arc(repo);
        let open = arc.terminal_panel_open.get_untracked();
        arc.terminal_panel_open.set(!open);
        if !open {
            arc.terminal_show_all.set(false);
        }
    }

    pub fn add_terminal(&self, repo: &str, tab: TerminalTab) {
        self.arc(repo).terminals.update(|list| list.push(tab));
    }

    pub fn update_terminal(&self, repo: &str, id: &str, update: impl FnOnce(&mut TerminalTab)) {
        self.arc(repo).terminals.update(|list| {
            if let Some(tab) = list.iter_mut().find(|t| t.id == id) {
                update(tab);
            }
        });
    }

    pub fn remove_terminal(&self, repo: &str, id: &str) {
        self.arc(repo)
            .terminals
            .update(|list| list.retain(|t| t.id != id));
    }

    pub fn toast(&self, kind: ToastKind, title: impl Into<String>, message: Option<String>) {
        self.push_toast(kind, title.into(), message, None);
    }

    fn push_toast(
        &self,
        kind: ToastKind,
        title: String,
        message: Option<String>,
        action: Option<ToastAction>,
    ) {
        let id = self.toast_seq.with_value(|n| n + 1);
        self.toast_seq.set_value(id);
        // #268: un error se queda hasta cerrarlo; un aviso con enlace dura más.
        let lifetime =
            crate::git_errors::toast_lifetime_ms(kind == ToastKind::Error, action.is_some());
        self.toasts.update(|t| {
            t.push(Toast {
                id,
                kind,
                title,
                message,
                action,
            })
        });
        if let Some(ms) = lifetime {
            let store = *self;
            set_timeout(move || store.dismiss(id), Duration::from_millis(ms));
        }
    }

    /// F-25.6: aviso no bloqueante tras una operación que reescribe historia
    /// (`reset --hard`, rebase, force push) con enlace a la vista Reflog.
    pub fn undo_hint(&self, repo: &str) {
        self.push_toast(
            ToastKind::Info,
            crate::i18n::t("reflog.hint_title"),
            None,
            Some(ToastAction {
                label: crate::i18n::t("reflog.hint_open"),
                repo: repo.to_string(),
                view: RepoView::Reflog,
            }),
        );
    }

    pub fn success(&self, title: impl Into<String>, message: Option<String>) {
        self.toast(ToastKind::Success, title, message);
    }

    pub fn dismiss(&self, id: u64) {
        self.toasts.try_update(|t| t.retain(|x| x.id != id));
    }

    /// Muestra un error de la capa de aplicación como toast.
    ///
    /// F-29.2: si lo causó un hook, abre su panel de detalle (salida y código) en su lugar.
    pub fn report(&self, e: &ErrorDto, title: &str) {
        self.report_retry(e, title, None);
    }

    /// Como `report`, con «Reintentar» en el panel del hook si la operación falló por uno.
    pub fn report_retry(&self, e: &ErrorDto, title: &str, retry: Option<Callback<()>>) {
        match &e.hook {
            Some(hook) => self.hook_failure.set(Some(HookFailureView {
                title: title.to_string(),
                failure: (**hook).clone(),
                retry,
            })),
            None => self.toast(ToastKind::Error, title, Some(e.message.clone())),
        }
    }

    pub fn set_ai_wizard(&self, open: bool) {
        self.ai_wizard_edit.set(None);
        self.ai_wizard_open.set(open);
    }

    /// F-12.1: abre el asistente con un proveedor ya configurado para cambiar modelo o clave.
    pub fn edit_ai_provider(&self, kind: AiProviderKind) {
        self.ai_wizard_edit.set(Some(kind));
        self.ai_wizard_open.set(true);
    }

    // ───────── Asistente (F-12.7, F-12.9) ─────────

    pub fn assistant_open(&self, repo: &str) -> RwSignal<bool> {
        RwSignal::from(self.arc(repo).assistant_open)
    }

    pub fn toggle_assistant(&self, repo: &str) {
        self.arc(repo).assistant_open.update(|o| *o = !*o);
    }

    pub fn set_assistant_open(&self, repo: &str, open: bool) {
        self.arc(repo).assistant_open.set(open);
    }

    /// F-04.4: resumen, descripción y *amend* del formulario de commit de una ruta.
    pub fn commit_fields(
        &self,
        repo: &str,
    ) -> (RwSignal<String>, RwSignal<String>, RwSignal<bool>) {
        let r = self.arc(repo);
        (
            RwSignal::from(r.commit_summary),
            RwSignal::from(r.commit_body),
            RwSignal::from(r.commit_amend),
        )
    }

    /// F-04.4: vacía el mensaje ya usado en un commit, exista o no el formulario.
    pub fn clear_commit_fields(&self, repo: &str, summary: &str, body: &str) {
        let r = self.arc(repo);
        let current = (
            r.commit_summary.get_untracked(),
            r.commit_body.get_untracked(),
        );
        if crate::commit_form::clears_message((&current.0, &current.1), (summary, body)) {
            r.commit_summary.set(String::new());
            r.commit_body.set(String::new());
            r.commit_amend.set(false);
        }
    }

    pub fn commit_draft(&self, repo: &str) -> RwSignal<Option<CommitDraft>> {
        RwSignal::from(self.arc(repo).commit_draft)
    }

    pub fn set_commit_draft(&self, repo: &str, draft: CommitDraft) {
        self.arc(repo).commit_draft.set(Some(draft));
    }

    pub fn pr_draft(&self, repo: &str) -> RwSignal<Option<PrDraft>> {
        RwSignal::from(self.arc(repo).pr_draft)
    }

    pub fn set_pr_draft(&self, repo: &str, draft: PrDraft) {
        self.arc(repo).pr_draft.set(Some(draft));
    }

    // ───────── Paleta de comandos y atajos (F-53) ─────────

    /// Orden pendiente para la pantalla del repositorio (fetch, pull, rama…).
    pub fn repo_command(&self, repo: &str) -> RwSignal<Option<RepoCommand>> {
        RwSignal::from(self.arc(repo).command)
    }

    pub fn send_repo_command(&self, repo: &str, command: RepoCommand) {
        self.arc(repo).command.set(Some(command));
    }

    /// Abre el diálogo «Nuevo tag» de la barra lateral.
    pub fn create_tag_tick(&self, repo: &str) -> RwSignal<u32> {
        RwSignal::from(self.arc(repo).create_tag_tick)
    }

    pub fn request_create_tag(&self, repo: &str) {
        self.arc(repo).create_tag_tick.update(|n| *n += 1);
    }

    /// F-02.5 (#173): señal que pide abrir el grafo inmersivo del Historial.
    pub fn graph_focus_tick(&self, repo: &str) -> RwSignal<u32> {
        RwSignal::from(self.arc(repo).graph_focus_tick)
    }

    /// Última petición de grafo inmersivo ya atendida (el Historial la usa al montarse).
    pub fn take_graph_focus_seen(&self, repo: &str) -> u32 {
        self.arc(repo).graph_focus_seen.get_untracked()
    }

    pub fn mark_graph_focus_seen(&self, repo: &str, tick: u32) {
        self.arc(repo).graph_focus_seen.set(tick);
    }

    /// F-02.5 (#173): muestra el Historial y abre el grafo inmersivo.
    pub fn request_graph_focus(&self, repo: &str) {
        let arc = self.arc(repo);
        // Solo se cambia de vista si hace falta: reasignar la misma remonta el Historial
        // y la vista nueva daría la petición por consumida.
        if arc.view.get_untracked() != RepoView::Graph {
            arc.view.set(RepoView::Graph);
        }
        arc.graph_focus_tick.update(|n| *n += 1);
        // El Historial pinta el worktree activo, que tiene su propio estado.
        if let Some(wt) = arc.worktree.get_untracked().filter(|wt| wt != repo) {
            self.arc(&wt).graph_focus_tick.update(|n| *n += 1);
        }
    }

    /// Abre el wizard «Crear worktree».
    pub fn create_worktree_tick(&self, repo: &str) -> RwSignal<u32> {
        RwSignal::from(self.arc(repo).create_worktree_tick)
    }

    pub fn request_create_worktree(&self, repo: &str) {
        self.arc(repo).create_worktree_tick.update(|n| *n += 1);
    }

    /// Enfoca el formulario de commit de la vista Cambios.
    pub fn commit_focus_tick(&self, repo: &str) -> RwSignal<u32> {
        RwSignal::from(self.arc(repo).commit_focus_tick)
    }

    /// #361: punto de estado de la pestaña del repositorio.
    pub fn tab_dot(&self, repo: &str) -> RwSignal<Option<crate::tab_status::TabDot>> {
        RwSignal::from(self.arc(repo).tab_dot)
    }

    /// #361: abre el flujo «Añadir repositorio» en `step`.
    pub fn open_add_repo(&self, step: crate::add_repo_flow::AddRepoStep) {
        self.palette_open.set(false);
        self.add_repo.set(Some(step));
    }

    /// #362: «Push tras commit» de la pestaña (compartido por Cambios y el panel WIP).
    pub fn push_after_commit(&self, repo: &str) -> RwSignal<bool> {
        RwSignal::from(self.arc(repo).push_after_commit)
    }

    pub fn request_commit_focus(&self, repo: &str) {
        self.arc(repo).commit_focus_tick.update(|n| *n += 1);
    }

    /// F-30: comparación pendiente de cargar en la vista «Comparar».
    pub fn compare_request(&self, repo: &str) -> RwSignal<Option<CompareRequest>> {
        RwSignal::from(self.arc(repo).compare_request)
    }

    /// F-30: abre «Comparar» con las refs indicadas (o las por defecto).
    pub fn request_compare(&self, repo: &str, base: Option<String>, compared: Option<String>) {
        let arc = self.arc(repo);
        arc.compare_request
            .set(Some(CompareRequest { base, compared }));
        arc.view.set(RepoView::Compare);
    }

    /// F-33: revisión pendiente de abrir en la vista «Revisión».
    pub fn review_request(&self, repo: &str) -> RwSignal<Option<ReviewTargetDto>> {
        RwSignal::from(self.arc(repo).review_request)
    }

    /// F-33: abre «Revisión» con una PR o una rama.
    pub fn request_review(&self, repo: &str, target: ReviewTargetDto) {
        let arc = self.arc(repo);
        arc.review_request.set(Some(target));
        arc.view.set(RepoView::Review);
    }

    /// F-30: adjunto pendiente para el asistente del repositorio.
    pub fn assistant_attachment(&self, repo: &str) -> RwSignal<Option<ChatAttachmentDto>> {
        RwSignal::from(self.arc(repo).assistant_attachment)
    }

    /// F-30: adjunta un contexto al asistente de `repo` y abre su panel (`panel_repo`).
    pub fn attach_to_assistant(&self, repo: &str, panel_repo: &str, attachment: ChatAttachmentDto) {
        self.arc(repo).assistant_attachment.set(Some(attachment));
        self.arc(panel_repo).assistant_open.set(true);
    }

    /// #392: commit pendiente de explicar en el asistente de `repo` (ruta activa).
    pub fn assistant_explain(&self, repo: &str) -> RwSignal<Option<String>> {
        RwSignal::from(self.arc(repo).assistant_explain)
    }

    /// #392: «Explicar con IA» abre el asistente (`panel_repo`) y le pide explicar `hash`.
    pub fn explain_in_assistant(&self, repo: &str, panel_repo: &str, hash: String) {
        self.arc(repo).assistant_explain.set(Some(hash));
        self.arc(panel_repo).assistant_open.set(true);
    }

    /// #94: archivo pendiente de abrir en la vista Cambios.
    pub fn changes_focus(&self, repo: &str) -> RwSignal<Option<(String, bool)>> {
        RwSignal::from(self.arc(repo).changes_focus)
    }

    /// #94: pide a Cambios que seleccione un archivo concreto (y su estado staged).
    pub fn request_changes_focus(&self, repo: &str, path: String, staged: bool) {
        self.arc(repo).changes_focus.set(Some((path, staged)));
    }

    /// F-11 (#372): historial abierto en el área central de la pestaña `tab`.
    pub fn file_history(&self, tab: &str) -> RwSignal<Option<FileHistoryTarget>> {
        RwSignal::from(self.arc(tab).file_history)
    }

    /// F-11 (#372): abre la vista central del historial de un archivo.
    pub fn open_file_history(&self, tab: &str, target: FileHistoryTarget) {
        self.arc(tab).file_history.set(Some(target));
    }

    /// F-11 (#372): cierra la vista central del historial.
    pub fn close_file_history(&self, tab: &str) {
        self.arc(tab).file_history.set(None);
    }
}
