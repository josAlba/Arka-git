//! Contrato IPC de Arka Git (ADR-0003, ADR-0008).
//!
//! Único crate que comparten la interfaz (WASM) y el backend. Solo contiene datos serializables:
//! cada mensaje CQRS es un `struct` que implementa [`Message`] con su `TYPE` estable y su `Output`.

use serde::{Deserialize, Serialize, de::DeserializeOwned};

// ───────────────────────────── Núcleo del contrato ─────────────────────────────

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

macro_rules! message {
    ($name:ident, $ty:literal, $kind:ident, $out:ty) => {
        impl Message for $name {
            const TYPE: &'static str = $ty;
            const KIND: MessageKind = MessageKind::$kind;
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

// ───────────────────────────── Sistema y ajustes ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentDto {
    pub git_version: Option<String>,
    pub gh_version: Option<String>,
    pub platform: String,
    pub app_version: String,
    pub home_dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Es,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PullMode {
    Merge,
    Rebase,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettingsDto {
    pub theme: Theme,
    pub language: Language,
    pub git_path: String,
    /// F-13.1: binario de `gh` (por defecto, `gh` del `PATH`).
    #[serde(default = "default_gh_path")]
    pub gh_path: String,
    pub pull_mode: PullMode,
    pub worktrees_base_dir: Option<String>,
    /// F-18.5: shell de la terminal integrada; `None` = `$SHELL` / PowerShell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_shell: Option<String>,
    /// F-18.4: terminal del sistema con la que abrir un worktree; `None` = detección automática.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_app: Option<String>,
    /// F-19.5: refresco automático del estado de las tarjetas de Proyectos, en minutos.
    /// `0` desactiva el refresco. Por defecto, cada 10 minutos.
    #[serde(default = "default_auto_refresh_minutes")]
    pub auto_refresh_minutes: u32,
    /// F-08.1: fetch automático (`fetch --all --prune`) del repositorio abierto, en minutos.
    /// `0` lo desactiva. Por defecto, cada 5 minutos; los ajustes antiguos lo reciben al leerse.
    #[serde(default = "default_auto_fetch_minutes")]
    pub auto_fetch_minutes: u32,
    /// #90: avatares de Gravatar. Activado por defecto (#169); el usuario puede desmarcarlo.
    /// Si está activo, la UI envía el hash MD5 del email a `gravatar.com`; nunca el email en claro.
    #[serde(default = "default_gravatar_enabled")]
    pub gravatar_enabled: bool,
    /// F-02.1/F-14 (#157): columnas del Historial persistidas globalmente.
    #[serde(default)]
    pub graph_columns: GraphColumnsDto,
    /// F-02.5 (#173): preferencias del grafo inmersivo (no se guarda zoom ni paneo).
    #[serde(default)]
    pub graph_focus: GraphFocusSettingsDto,
    /// F-28: notificaciones del sistema cuando la ventana no tiene el foco (activadas por defecto).
    #[serde(default = "default_notifications_enabled")]
    pub notifications_enabled: bool,
    /// F-31: badges de firma en el Historial (activados por defecto).
    #[serde(default = "default_signature_badges")]
    pub signature_badges: bool,
    /// F-31: `GNUPGHOME` con el que se verifican las firmas GPG; `None` = el del entorno.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gnupg_home: Option<String>,
    /// F-34.5: buscar actualizaciones al arrancar (solo si el updater está configurado).
    #[serde(default = "default_check_updates_on_start")]
    pub check_updates_on_start: bool,
    /// F-42: qué hace el botón de cerrar la ventana (por defecto, seguir en segundo plano).
    #[serde(default)]
    pub close_behavior: CloseBehavior,
    /// F-42.8: arrancar con el sistema (oculto en la bandeja). Desactivado por defecto; solo
    /// lo cambia `SetLaunchAtLogin`, que además lo registra en el sistema operativo.
    #[serde(default)]
    pub launch_at_login: bool,
}

/// F-42: comportamiento al cerrar la ventana principal.
///
/// Sin bandeja del sistema (Linux sin StatusNotifier) «segundo plano» cae a «salir».
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CloseBehavior {
    /// Oculta la ventana y deja Arka en la bandeja.
    #[default]
    Background,
    /// Termina la app como siempre.
    Quit,
}

/// F-02.5 (#173): disposición del grafo inmersivo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphLayoutModeDto {
    /// Líneas octilineales estilo plano de metro (recomendado).
    #[default]
    Metro,
    /// Curvas del Historial clásico.
    Topological,
}

/// F-02.5 (#173): qué se hace con lo que no coincide con los filtros del mapa.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphFocusModeDto {
    /// Todo visible; las coincidencias llevan un halo leve.
    Context,
    /// Lo que no coincide queda en gris atenuado.
    #[default]
    Dimmed,
    /// Solo se ven las coincidencias.
    Hide,
}

/// F-02.5 (#173): densidad de las etiquetas junto a las estaciones.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphLabelDensityDto {
    #[default]
    Full,
    Compact,
    Hidden,
}

/// F-02.5 (#173): ajustes persistentes del grafo inmersivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphFocusSettingsDto {
    #[serde(default)]
    pub layout: GraphLayoutModeDto,
    #[serde(default)]
    pub focus: GraphFocusModeDto,
    #[serde(default)]
    pub labels: GraphLabelDensityDto,
    #[serde(default = "default_true")]
    pub avatars: bool,
    #[serde(default = "default_true")]
    pub minimap: bool,
}

impl Default for GraphFocusSettingsDto {
    fn default() -> Self {
        Self {
            layout: GraphLayoutModeDto::default(),
            focus: GraphFocusModeDto::default(),
            labels: GraphLabelDensityDto::default(),
            avatars: true,
            minimap: true,
        }
    }
}

/// F-02.1/F-14 (#157): modo de la columna de autor en el Historial.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphAuthorModeDto {
    #[default]
    AvatarName,
    AvatarOnly,
    Hidden,
}

/// F-02.1/F-14 (#157): anchos y visibilidad de las columnas del Historial.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphColumnsDto {
    /// Ancho extra del grafo; `0` = el calculado por los carriles.
    #[serde(default)]
    pub graph_width: u32,
    #[serde(default = "default_author_width")]
    pub author_width: u32,
    #[serde(default = "default_date_width")]
    pub date_width: u32,
    #[serde(default = "default_hash_width")]
    pub hash_width: u32,
    /// #173: columna «Rama / Tag» a la izquierda del grafo.
    #[serde(default = "default_refs_width")]
    pub refs_width: u32,
    #[serde(default = "default_true")]
    pub show_graph: bool,
    #[serde(default)]
    pub author_mode: GraphAuthorModeDto,
    #[serde(default = "default_true")]
    pub show_date: bool,
    #[serde(default = "default_true")]
    pub relative_date: bool,
    #[serde(default = "default_true")]
    pub show_hash: bool,
    #[serde(default = "default_true")]
    pub show_refs: bool,
    #[serde(default = "default_true")]
    pub show_badges: bool,
    /// F-02.7: tamaño del grafo en % (carriles, nodos y avatares); `100` = el normal.
    #[serde(default = "default_graph_scale")]
    pub graph_scale: u32,
}

/// F-02.7: límites y paso del tamaño del grafo (en %).
pub const GRAPH_SCALE_MIN: u32 = 60;
pub const GRAPH_SCALE_MAX: u32 = 160;
pub const GRAPH_SCALE_STEP: u32 = 20;

fn default_graph_scale() -> u32 {
    100
}

fn default_author_width() -> u32 {
    120
}
fn default_date_width() -> u32 {
    96
}
fn default_hash_width() -> u32 {
    60
}
fn default_refs_width() -> u32 {
    170
}

impl Default for GraphColumnsDto {
    fn default() -> Self {
        Self {
            graph_width: 0,
            author_width: default_author_width(),
            date_width: default_date_width(),
            hash_width: default_hash_width(),
            refs_width: default_refs_width(),
            show_graph: true,
            author_mode: GraphAuthorModeDto::AvatarName,
            show_date: true,
            relative_date: true,
            show_hash: true,
            show_refs: true,
            show_badges: true,
            graph_scale: default_graph_scale(),
        }
    }
}

impl GraphColumnsDto {
    /// Acota los anchos para que ninguna columna quede inutilizable.
    pub fn sanitized(mut self) -> Self {
        self.author_width = self.author_width.clamp(48, 320);
        self.date_width = self.date_width.clamp(64, 240);
        self.hash_width = self.hash_width.clamp(48, 140);
        self.refs_width = self.refs_width.clamp(80, 360);
        self.graph_width = self.graph_width.min(600);
        self.graph_scale = self.graph_scale.clamp(GRAPH_SCALE_MIN, GRAPH_SCALE_MAX);
        self
    }
}

/// F-19.5: valor por defecto del refresco automático (10 min).
pub const DEFAULT_AUTO_REFRESH_MINUTES: u32 = 10;
/// F-19.5: máximo aceptado para el refresco automático (24 h; `0` = desactivado).
pub const MAX_AUTO_REFRESH_MINUTES: u32 = 1440;

fn default_auto_refresh_minutes() -> u32 {
    DEFAULT_AUTO_REFRESH_MINUTES
}

/// F-08.1: valor por defecto del fetch automático (5 min).
pub const DEFAULT_AUTO_FETCH_MINUTES: u32 = 5;
/// F-08.1: máximo aceptado para el fetch automático (2 h; `0` = desactivado).
pub const MAX_AUTO_FETCH_MINUTES: u32 = 120;

fn default_auto_fetch_minutes() -> u32 {
    DEFAULT_AUTO_FETCH_MINUTES
}

/// #169: Gravatar viene activado por defecto; el usuario puede desmarcarlo en Ajustes.
pub const DEFAULT_GRAVATAR_ENABLED: bool = true;

fn default_gravatar_enabled() -> bool {
    DEFAULT_GRAVATAR_ENABLED
}

/// F-28: las notificaciones del sistema vienen activadas.
pub const DEFAULT_NOTIFICATIONS_ENABLED: bool = true;

fn default_notifications_enabled() -> bool {
    DEFAULT_NOTIFICATIONS_ENABLED
}

/// F-31: los badges de firma del Historial vienen activados.
pub const DEFAULT_SIGNATURE_BADGES: bool = true;

fn default_signature_badges() -> bool {
    DEFAULT_SIGNATURE_BADGES
}

/// F-34.5: la comprobación al arrancar viene activada (no hace nada sin clave pública).
pub const DEFAULT_CHECK_UPDATES_ON_START: bool = true;

fn default_check_updates_on_start() -> bool {
    DEFAULT_CHECK_UPDATES_ON_START
}

/// F-13.1: `gh` del `PATH` mientras el usuario no indique otra ruta en Ajustes.
pub const DEFAULT_GH_PATH: &str = "gh";

fn default_gh_path() -> String {
    DEFAULT_GH_PATH.into()
}

impl Default for AppSettingsDto {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            language: Language::Es,
            git_path: "git".into(),
            gh_path: DEFAULT_GH_PATH.into(),
            pull_mode: PullMode::Merge,
            worktrees_base_dir: None,
            terminal_shell: None,
            terminal_app: None,
            auto_refresh_minutes: DEFAULT_AUTO_REFRESH_MINUTES,
            auto_fetch_minutes: DEFAULT_AUTO_FETCH_MINUTES,
            gravatar_enabled: DEFAULT_GRAVATAR_ENABLED,
            graph_columns: GraphColumnsDto::default(),
            graph_focus: GraphFocusSettingsDto::default(),
            notifications_enabled: DEFAULT_NOTIFICATIONS_ENABLED,
            signature_badges: DEFAULT_SIGNATURE_BADGES,
            gnupg_home: None,
            check_updates_on_start: DEFAULT_CHECK_UPDATES_ON_START,
            close_behavior: CloseBehavior::Background,
            launch_at_login: false,
        }
    }
}

/// Deserializa un `Option<Option<T>>` distinguiendo «campo ausente» de `null`.
///
/// Sin esto, serde convierte `null` en `None` también en el `Option` exterior y un patch no puede
/// pedir «vuelve al valor por defecto» (`Some(None)`), que es justo lo que envían los botones de
/// Ajustes al vaciar un campo.
fn double_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_path: Option<String>,
    /// F-13.1: ruta del binario `gh`; vacío vuelve a `gh` del `PATH`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "double_option"
    )]
    pub gh_path: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_mode: Option<PullMode>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "double_option"
    )]
    pub worktrees_base_dir: Option<Option<String>>,
    /// F-18.5: `Some(None)` o vacío vuelve al shell por defecto.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "double_option"
    )]
    pub terminal_shell: Option<Option<String>>,
    /// F-18.4: `Some(None)` o vacío vuelve a la detección automática.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "double_option"
    )]
    pub terminal_app: Option<Option<String>>,
    /// F-19.5: `Some(0)` desactiva el refresco; si falta, se conserva el valor guardado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_refresh_minutes: Option<u32>,
    /// F-08.1: `Some(0)` desactiva el fetch automático; si falta, se conserva el valor guardado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_fetch_minutes: Option<u32>,
    /// #90: activa o desactiva los avatares de Gravatar; si falta, se conserva el valor guardado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gravatar_enabled: Option<bool>,
    /// F-02.1/F-14 (#157): columnas del Historial; ausente conserva las guardadas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph_columns: Option<GraphColumnsDto>,
    /// F-02.5 (#173): preferencias del grafo inmersivo; ausente conserva las guardadas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph_focus: Option<GraphFocusSettingsDto>,
    /// F-28: activa o desactiva las notificaciones del sistema; si falta, se conserva el valor guardado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notifications_enabled: Option<bool>,
    /// F-31: muestra u oculta los badges de firma; si falta, se conserva el valor guardado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature_badges: Option<bool>,
    /// F-31: `Some(None)` o vacío vuelve al `GNUPGHOME` del entorno.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "double_option"
    )]
    pub gnupg_home: Option<Option<String>>,
    /// F-34.5: activa o desactiva la búsqueda al arrancar; si falta, se conserva el valor guardado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_updates_on_start: Option<bool>,
    /// F-42: «seguir en segundo plano» o «salir» al cerrar; si falta, se conserva.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close_behavior: Option<CloseBehavior>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemEnvironment;
message!(
    SystemEnvironment,
    "system.environment",
    Query,
    EnvironmentDto
);

/// Unidad o punto de montaje con espacio disponible (F-16.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeDto {
    /// Nombre legible de la unidad (p. ej. «Macintosh HD», «C:» o el dispositivo).
    pub name: String,
    /// Punto de montaje normalizado por el sistema.
    pub mount_point: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    /// `available_bytes` por debajo del umbral de poco espacio (5 GB).
    pub is_low_space: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemVolumes;
message!(SystemVolumes, "system.volumes", Query, Vec<VolumeDto>);

// ───────────────────────────── Software de terceros (F-43) ─────────────────────────────

/// Herramientas externas de las que depende Arka.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThirdPartyToolId {
    Git,
    Gh,
    Engram,
}

/// Una forma de instalar una herramienta en el sistema actual.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallMethodDto {
    /// Id estable dentro de la herramienta (`brew`, `go`, `winget`…).
    pub id: String,
    /// Nombre legible («Homebrew»).
    pub label: String,
    /// Comando copiable tal cual (solo para mostrar).
    pub command: String,
    /// El instalador está disponible y no necesita privilegios: Arka puede ejecutarlo.
    pub automatic: bool,
}

/// Estado de una herramienta externa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThirdPartyToolDto {
    pub id: ThirdPartyToolId,
    pub name: String,
    /// Para qué la usa Arka.
    pub purpose: String,
    pub required: bool,
    pub installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Documentación oficial de instalación.
    pub docs_url: String,
    #[serde(default)]
    pub install_methods: Vec<InstallMethodDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ThirdPartyTools;
message!(
    ThirdPartyTools,
    "system.thirdPartyTools",
    Query,
    Vec<ThirdPartyToolDto>
);

/// Ejecuta un método de instalación automático. Si falla, el error lleva la salida del instalador.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallThirdPartyTool {
    pub tool: ThirdPartyToolId,
    pub method: String,
}
message!(
    InstallThirdPartyTool,
    "system.installThirdPartyTool",
    Command,
    ()
);

// ───────────────────────────── Auditoría de comandos (F-15) ─────────────────────────────

/// Origen de una ejecución auditada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuditOriginDto {
    Git,
    Gh,
}

/// Una ejecución de `git`/`gh` tal como la muestra el panel de auditoría.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntryDto {
    pub id: u64,
    /// Fecha y hora RFC 3339 con milisegundos.
    pub at: String,
    pub origin: AuditOriginDto,
    /// Binario ejecutado (`git` o `gh`).
    pub command: String,
    /// Argumentos exactos, después de quitar secretos.
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub duration_ms: u64,
    pub code: i32,
    /// Primera línea útil de la salida (corta).
    pub summary: String,
    /// Salida resumida y redactada.
    pub output: String,
    pub output_truncated: bool,
}

/// `audit.entries`: consulta el registro de comandos ejecutados (más reciente primero).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogEntries {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<AuditOriginDto>,
    /// Ruta base del repositorio; también incluye comandos ejecutados en sus worktrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}
message!(AuditLogEntries, "audit.entries", Query, Vec<AuditEntryDto>);

/// `audit.clear`: vacía el registro en memoria.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClearAuditLog;
message!(ClearAuditLog, "audit.clear", Command, ());

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GetSettings;
message!(GetSettings, "settings.get", Query, AppSettingsDto);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateSettings {
    pub patch: SettingsPatch,
}
message!(UpdateSettings, "settings.update", Command, ());

/// F-42.8: activa o desactiva «Arrancar con el sistema» (registro del SO + ajuste guardado).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SetLaunchAtLogin {
    pub enabled: bool,
}
message!(SetLaunchAtLogin, "settings.setLaunchAtLogin", Command, ());

// ───────────────────────────── Workspace (F-01, F-19) ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentRepositoryDto {
    pub path: String,
    pub name: String,
    pub last_opened_at: String,
    pub favorite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastCommitDto {
    pub summary: String,
    pub date: String,
    pub author: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSnapshotDto {
    pub path: String,
    pub name: String,
    pub exists: bool,
    pub branch: Option<String>,
    pub dirty_count: u32,
    pub ahead: u32,
    pub behind: u32,
    pub upstream: Option<String>,
    pub last_commit: Option<LastCommitDto>,
    /// 84 días, del más antiguo al más reciente.
    pub recent_activity: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectDto {
    pub is_repository: bool,
    pub root: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LicenseKind {
    #[serde(rename = "MIT")]
    Mit,
    #[serde(rename = "Apache-2.0")]
    Apache2,
    #[serde(rename = "GPL-3.0")]
    Gpl3,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UrlValidationDto {
    pub valid: bool,
    pub error: Option<String>,
    pub suggested_name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkspaceRecents;
message!(
    WorkspaceRecents,
    "workspace.recents",
    Query,
    Vec<RecentRepositoryDto>
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceSnapshot {
    pub path: String,
}
message!(
    WorkspaceSnapshot,
    "workspace.snapshot",
    Query,
    ProjectSnapshotDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceInspect {
    pub path: String,
}
message!(WorkspaceInspect, "workspace.inspect", Query, InspectDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidateCloneUrl {
    pub url: String,
}
message!(
    ValidateCloneUrl,
    "workspace.validateCloneUrl",
    Query,
    UrlValidationDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenRepository {
    pub path: String,
}
message!(
    OpenRepository,
    "workspace.open",
    Command,
    RecentRepositoryDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitRepository {
    pub parent_dir: String,
    pub name: String,
    pub initial_branch: String,
    pub gitignore_template: Option<String>,
    pub license: Option<LicenseKind>,
    pub with_readme: bool,
    #[serde(default)]
    pub author_name: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathDto {
    pub path: String,
}
message!(InitRepository, "workspace.init", Command, PathDto);

/// Streaming: emite líneas de progreso de git.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloneRepository {
    pub url: String,
    pub parent_dir: String,
    pub directory_name: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub depth: Option<u32>,
    /// F-40.1: clonado parcial (`--filter=blob:none` / `tree:0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<PartialCloneFilterDto>,
    /// F-40.1: sparse checkout en cono con estas carpetas (`--sparse` + `sparse-checkout set`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sparse: Option<Vec<String>>,
    /// F-26.15: «Descargar objetos LFS» desactivado ⇒ `GIT_LFS_SKIP_SMUDGE=1` (solo punteros).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skip_lfs: bool,
}
message!(CloneRepository, "workspace.clone", Command, PathDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToggleFavorite {
    pub path: String,
}
message!(ToggleFavorite, "workspace.toggleFavorite", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveRecent {
    pub path: String,
}
message!(RemoveRecent, "workspace.remove", Command, ());

// ── F-19.2: grupos de proyectos ──

/// Grupo editable de la pantalla de Proyectos («Trabajo», «Personal», «OSS»…).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGroupDto {
    pub id: String,
    pub name: String,
}

/// Asignación de un repositorio (por ruta) a un grupo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectAssignmentDto {
    pub path: String,
    pub group_id: String,
}

/// Grupos y asignaciones persistidos en `workspace-groups.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGroupsDto {
    pub groups: Vec<ProjectGroupDto>,
    /// Un repositorio pertenece a 0..1 grupo: claves únicas por ruta.
    pub assignments: Vec<ProjectAssignmentDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkspaceGroups;
message!(WorkspaceGroups, "workspace.groups", Query, ProjectGroupsDto);

/// Crea (sin `id`) o renombra (con `id`) un grupo.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveProjectGroup {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
}
// Devuelve el id del grupo (ADR-0014); la UI relee con `WorkspaceGroups`.
message!(SaveProjectGroup, "workspace.saveGroup", Command, String);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteProjectGroup {
    pub id: String,
}
message!(DeleteProjectGroup, "workspace.deleteGroup", Command, ());

/// Asigna (`group_id = Some`) o quita de su grupo (`None`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignProjectGroup {
    pub path: String,
    #[serde(default)]
    pub group_id: Option<String>,
}
message!(AssignProjectGroup, "workspace.assignGroup", Command, ());

// ── F-19.6: escanear carpeta en busca de repositorios ──

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedRepositoryDto {
    pub path: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanFolderResultDto {
    pub root: String,
    /// Profundidad efectiva usada en el recorrido (1–6).
    pub depth: u8,
    /// Ordenados por ruta; nunca incluye `.git`, carpetas ocultas ni enlaces simbólicos.
    pub repositories: Vec<ScannedRepositoryDto>,
    /// Se alcanzó el límite de seguridad y puede haber más repositorios.
    pub truncated: bool,
}

/// F-19.6: repositorios git encontrados bajo `path` hasta `depth` niveles.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanWorkspaceFolder {
    pub path: String,
    pub depth: u8,
}
message!(
    ScanWorkspaceFolder,
    "workspace.scanFolder",
    Query,
    ScanFolderResultDto
);

/// F-19.6: registra en recientes los repositorios seleccionados del escaneo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddWorkspaceRepositories {
    pub paths: Vec<String>,
}
message!(
    AddWorkspaceRepositories,
    "workspace.addRepositories",
    Command,
    ()
);

// ───────────────────────────── Version control (F-02, F-04, F-05, F-08) ─────────────────────────────

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MergesFilter {
    #[default]
    All,
    Only,
    Exclude,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryFilterDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub branches: Vec<String>,
    /// AAAA-MM-DD
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// AAAA-MM-DD
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    #[serde(default)]
    pub merges: MergesFilter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FilterKey {
    Text,
    Author,
    Branches,
    Since,
    Until,
    Path,
    Hash,
    Merges,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterChipDto {
    pub key: FilterKey,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RefKind {
    Local,
    Remote,
    Tag,
    Head,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RefLocation {
    Local,
    Remote,
    Both,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefLabelDto {
    pub name: String,
    pub kind: RefKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<RefLocation>,
    #[serde(default)]
    pub is_current: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeKind {
    Straight,
    Merge,
    Fork,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphEdgeDto {
    pub from: u32,
    pub to: u32,
    pub kind: EdgeKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphRowDto {
    pub hash: String,
    pub short_hash: String,
    pub parents: Vec<String>,
    pub summary: String,
    pub author_name: String,
    pub author_email: String,
    pub date: String,
    pub refs: Vec<RefLabelDto>,
    pub lane: u32,
    pub color: u32,
    pub edges: Vec<GraphEdgeDto>,
    pub width: u32,
    /// Worktrees cuyo HEAD es este commit, con su color estable (F-16.6).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub worktrees: Vec<WorktreeChipDto>,
    /// Commit local aún no subido al upstream.
    pub unpushed: bool,
    /// Commit del remoto aún no integrado en local.
    pub remote_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphPageDto {
    pub rows: Vec<GraphRowDto>,
    pub has_more: bool,
    pub chips: Vec<FilterChipDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitFileDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_path: Option<String>,
    /// A, M, D, R, C, T o U
    pub status: String,
    pub additions: u32,
    pub deletions: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDetailDto {
    pub hash: String,
    pub parents: Vec<String>,
    pub summary: String,
    pub body: String,
    pub author_name: String,
    pub author_email: String,
    pub author_date: String,
    pub committer_name: String,
    pub committer_date: String,
    pub files: Vec<CommitFileDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileState {
    Unmodified,
    Modified,
    Added,
    Deleted,
    Renamed,
    Copied,
    Typechange,
    Untracked,
    Ignored,
    Conflicted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChangeDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_path: Option<String>,
    pub index: FileState,
    pub worktree: FileState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RepoOperation {
    Merge,
    Rebase,
    CherryPick,
    Revert,
    /// F-36: `git am` detenido (marcador `rebase-apply/applying`).
    Am,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusDto {
    pub branch: Option<String>,
    pub detached: bool,
    pub head: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub staged: Vec<FileChangeDto>,
    pub unstaged: Vec<FileChangeDto>,
    pub conflicted: Vec<FileChangeDto>,
    pub operation: Option<RepoOperation>,
    pub can_commit: bool,
    /// F-26.1: entradas que son submódulos con cambios (para no pintarlas como archivos).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub submodules: Vec<SubmoduleChangeDto>,
}

/// F-26.1: cambio de un submódulo según `git status --porcelain=v2` (campo `S<c><m><u>`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmoduleChangeDto {
    pub path: String,
    /// El commit del submódulo no es el registrado en el repositorio.
    pub commit_changed: bool,
    /// Hay cambios con seguimiento dentro del submódulo.
    pub modified: bool,
    /// Hay archivos sin seguimiento dentro del submódulo.
    pub untracked: bool,
}

/// Tamaño del repositorio según `git count-objects -v` (F-17.1).
///
/// Los tamaños viajan en bytes (git los da en KiB) para que la UI no tenga que
/// conocer la unidad ni repetir la conversión.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoSizeDto {
    pub loose_objects: u64,
    pub packed_objects: u64,
    pub packs: u32,
    pub loose_size_bytes: u64,
    pub pack_size_bytes: u64,
    pub prune_packable: u64,
    pub garbage_objects: u64,
    pub garbage_size_bytes: u64,
    pub total_bytes: u64,
    /// Ahorro frente a `VcRepoSize::baseline_bytes` (solo si se pidió).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_percent: Option<u32>,
}

/// Rama remota que ya no existe en el remoto pero sigue en `refs/remotes` (F-17.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StaleRemoteBranchDto {
    pub remote: String,
    /// Referencia local completa (`origin/feature/vieja`).
    pub full_name: String,
    /// Nombre corto de la rama (`feature/vieja`).
    pub branch: String,
}

/// Panel «Salud del repo» (F-17.2): almacén, ramas obsoletas y worktrees huérfanos.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoHealthDto {
    pub size: RepoSizeDto,
    #[serde(default)]
    pub remotes: Vec<String>,
    #[serde(default)]
    pub stale_remote_branches: Vec<StaleRemoteBranchDto>,
    #[serde(default)]
    pub orphan_worktrees: Vec<PrunableWorktreeDto>,
}

/// Muestra diaria del tamaño del repositorio para la gráfica «Evolución» (F-17.2).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoSizeSampleDto {
    /// Día local de la muestra en ISO (`2026-12-08`).
    pub day: String,
    pub total_bytes: u64,
    #[serde(default)]
    pub loose_bytes: u64,
    #[serde(default)]
    pub pack_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FsckFindingKindDto {
    Dangling,
    Broken,
}

/// Objeto señalado por `git fsck` (F-17.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsckFindingDto {
    pub kind: FsckFindingKindDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_type: Option<String>,
    pub hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Resultado legible de `git fsck` (F-17.3).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsckReportDto {
    /// `false` solo cuando hay objetos rotos o errores; un dangling no invalida el repo.
    pub ok: bool,
    #[serde(default)]
    pub dangling: Vec<FsckFindingDto>,
    #[serde(default)]
    pub broken: Vec<FsckFindingDto>,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub errors: Vec<String>,
}

/// Tarea de `git maintenance` con su frecuencia declarada (F-17.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceTaskDto {
    pub name: String,
    pub schedule: String,
}

/// Estado del mantenimiento programado del repositorio (F-17.4).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceStatusDto {
    /// La versión de git instalada soporta `git maintenance` (>= 2.30).
    pub supported: bool,
    /// El repositorio está registrado en el planificador del sistema.
    pub enabled: bool,
    #[serde(default)]
    pub tasks: Vec<MaintenanceTaskDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BranchKind {
    Local,
    Remote,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchDto {
    pub name: String,
    pub short_name: String,
    pub kind: BranchKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    pub head: String,
    pub is_current: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// Local: tiene rama remota equivalente. Remota: hay rama local que la sigue.
    pub counterpart: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagDto {
    pub name: String,
    pub head: String,
}

/// F-10: tag con metadatos para el listado de la barra lateral.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagInfoDto {
    pub name: String,
    /// Commit al que apunta (ya «pelado» si el tag es anotado).
    pub head: String,
    pub annotated: bool,
    /// ISO 8601.
    pub date: String,
    /// Mensaje del tag anotado; `None` en los ligeros.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// El tag existe en al menos un remoto configurado.
    pub published: bool,
}

/// F-10: resultado del push de un tag concreto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagPushResultDto {
    pub name: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// F-08: remoto configurado con su URL de fetch y de push.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDto {
    pub name: String,
    pub fetch_url: String,
    pub push_url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchesDto {
    pub local: Vec<BranchDto>,
    pub remote: Vec<BranchDto>,
    pub tags: Vec<TagDto>,
    pub remotes: Vec<RemoteDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorDto {
    pub name: String,
    pub email: String,
    pub commits: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcHistory {
    pub repo: String,
    pub filter: HistoryFilterDto,
    pub skip: u32,
    pub limit: u32,
}
message!(VcHistory, "vc.history", Query, GraphPageDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcCommitDetail {
    pub repo: String,
    pub hash: String,
    /// #94: padre contra el que calcular el diff en merges; `None` = primer padre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
}
message!(VcCommitDetail, "vc.commit", Query, CommitDetailDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcCommitFileDiff {
    pub repo: String,
    pub hash: String,
    pub path: String,
    /// #94: padre contra el que calcular el diff en merges; `None` = primer padre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
}
message!(VcCommitFileDiff, "vc.commitFileDiff", Query, String);

/// F-11: commit que tocó un archivo concreto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileHistoryEntryDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
    pub author_email: String,
    /// ISO 8601.
    pub date: String,
    /// `A`, `M`, `D`, `R`, `C`, `T`…
    pub status: String,
    /// Ruta anterior cuando el commit renombró o copió el archivo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_path: Option<String>,
}

/// F-11: página del historial de un archivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileHistoryPageDto {
    pub rows: Vec<FileHistoryEntryDto>,
    pub has_more: bool,
}

/// F-11: una línea de blame con su número en el archivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlameLineDto {
    pub line_no: u32,
    pub text: String,
}

/// F-11: líneas consecutivas atribuidas al mismo commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlameGroupDto {
    pub hash: String,
    pub short_hash: String,
    pub author_name: String,
    pub author_email: String,
    pub date: String,
    pub summary: String,
    /// Líneas del archivo que aún no tienen commit.
    pub uncommitted: bool,
    pub lines: Vec<BlameLineDto>,
}

/// F-11: blame completo de un archivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlameDto {
    pub path: String,
    /// git no puede atribuir líneas de un archivo binario.
    pub binary: bool,
    pub total_lines: u32,
    pub groups: Vec<BlameGroupDto>,
}

/// F-11: historial de un archivo (`git log --follow`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcFileHistory {
    pub repo: String,
    pub path: String,
    #[serde(default)]
    pub skip: u32,
    pub limit: u32,
}
message!(VcFileHistory, "vc.fileHistory", Query, FileHistoryPageDto);

/// F-11: blame de un archivo (`git blame --line-porcelain`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcBlame {
    pub repo: String,
    pub path: String,
}
message!(VcBlame, "vc.blame", Query, BlameDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcStatus {
    pub repo: String,
}
message!(VcStatus, "vc.status", Query, StatusDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcDiff {
    pub repo: String,
    pub path: String,
    pub staged: bool,
}
message!(VcDiff, "vc.diff", Query, String);

/// Tipo de línea de un diff unificado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffLineKindDto {
    Context,
    Add,
    Remove,
}

/// Línea de un hunk. `index` es la posición dentro del hunk y se usa en la selección.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLineDto {
    pub index: u32,
    pub kind: DiffLineKindDto,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_no: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_no: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_newline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffHunkDto {
    pub index: u32,
    pub old_start: u32,
    pub old_count: u32,
    pub new_start: u32,
    pub new_count: u32,
    /// Texto tras el `@@` de cierre (incluye el espacio inicial).
    pub section: String,
    pub lines: Vec<DiffLineDto>,
}

/// Diff estructurado de un archivo del árbol de trabajo (F-04.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDiffDto {
    pub path: String,
    /// Huella del diff original: el comando la reenvía para detectar cambios concurrentes.
    pub fingerprint: String,
    pub binary: bool,
    pub added: u32,
    pub removed: u32,
    pub hunks: Vec<DiffHunkDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcFileDiff {
    pub repo: String,
    pub path: String,
    pub staged: bool,
}
message!(VcFileDiff, "vc.fileDiff", Query, FileDiffDto);

/// Operación de una selección parcial sobre el índice o el árbol de trabajo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffApplyModeDto {
    Stage,
    Unstage,
    Discard,
}

/// Hunk seleccionado. `lines` son índices dentro de `DiffHunkDto.lines`; vacío = todo el hunk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HunkSelectionDto {
    pub hunk: u32,
    #[serde(default)]
    pub lines: Vec<u32>,
}

/// Aplica una selección de hunks/líneas (F-04.2 stage/unstage, F-04.3 discard).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyDiffSelection {
    pub repo: String,
    pub path: String,
    /// `FileDiffDto.fingerprint` devuelto por la query.
    pub fingerprint: String,
    pub mode: DiffApplyModeDto,
    pub hunks: Vec<HunkSelectionDto>,
}
message!(ApplyDiffSelection, "vc.applyDiffSelection", Command, ());

/// F-17.1: tamaño actual del repositorio (`git count-objects -v`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcRepoSize {
    pub repo: String,
    /// Total previo en bytes: si se indica, el DTO incluye el ahorro logrado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline_bytes: Option<u64>,
}
message!(VcRepoSize, "vc.repoSize", Query, RepoSizeDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcBranches {
    pub repo: String,
}
message!(VcBranches, "vc.branches", Query, BranchesDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcAuthors {
    pub repo: String,
}
message!(VcAuthors, "vc.authors", Query, Vec<AuthorDto>);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidateBranchName {
    pub name: String,
}
message!(
    ValidateBranchName,
    "vc.validateBranchName",
    Query,
    ValidationDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidateCommitMessage {
    pub summary: String,
    pub body: String,
}
message!(
    ValidateCommitMessage,
    "vc.validateCommitMessage",
    Query,
    ValidationDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stage {
    pub repo: String,
    pub paths: Vec<String>,
}
message!(Stage, "vc.stage", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Unstage {
    pub repo: String,
    pub paths: Vec<String>,
}
message!(Unstage, "vc.unstage", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Discard {
    pub repo: String,
    pub paths: Vec<String>,
}
message!(Discard, "vc.discard", Command, ());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HashDto {
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Commit {
    pub repo: String,
    pub summary: String,
    pub body: String,
    pub amend: bool,
    /// #362: «Saltar hooks» (`git commit --no-verify`).
    #[serde(default)]
    pub no_verify: bool,
}
message!(Commit, "vc.commit.create", Command, HashDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checkout {
    pub repo: String,
    #[serde(rename = "ref")]
    pub reference: String,
}
message!(Checkout, "vc.checkout", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateBranch {
    pub repo: String,
    pub name: String,
    pub from: String,
    pub checkout: bool,
}
message!(CreateBranch, "vc.createBranch", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteBranch {
    pub repo: String,
    pub name: String,
    pub force: bool,
}
message!(DeleteBranch, "vc.deleteBranch", Command, ());

/// Streaming: progreso de git.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fetch {
    pub repo: String,
    /// F-08.1: fetch automático en segundo plano. Nunca pide credenciales de forma interactiva
    /// (ni terminal, ni askpass, ni ventanas del gestor de credenciales) y tiene tiempo límite.
    #[serde(default)]
    pub unattended: bool,
}
message!(Fetch, "vc.fetch", Command, ());

/// Streaming: progreso de git.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pull {
    pub repo: String,
    pub rebase: bool,
    /// `git pull --ff-only` (solo avance rápido).
    #[serde(default)]
    pub ff_only: bool,
}
message!(Pull, "vc.pull", Command, ());

/// Streaming: progreso de git.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Push {
    pub repo: String,
    pub set_upstream: bool,
}
message!(Push, "vc.push", Command, ());

// ───────────────────────────── Remotos y force push (F-08) ─────────────────────────────

/// F-08: remotos configurados con sus URLs de fetch/push.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcRemotes {
    pub repo: String,
}
message!(VcRemotes, "vc.remotes", Query, Vec<RemoteDto>);

/// F-08: validación en vivo del nombre y la URL de un remoto.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteValidationDto {
    pub valid: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidateRemote {
    pub name: String,
    pub url: String,
}
message!(
    ValidateRemote,
    "vc.validateRemote",
    Query,
    RemoteValidationDto
);

/// F-08: commit del remoto que se perdería con un force push.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LostCommitDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
    /// ISO 8601.
    pub date: String,
}

/// F-08: estado previo al force push con lease.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForcePushPreviewDto {
    pub remote: String,
    pub branch: String,
    /// Referencia completa en el remoto, p. ej. `refs/heads/main`.
    pub remote_ref: String,
    pub local_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_hash: Option<String>,
    /// `false` cuando el push normal se rechazaría por no ser avance rápido.
    pub fast_forward: bool,
    /// Commits del remoto que no están en local y se perderían.
    #[serde(default)]
    pub lost_commits: Vec<LostCommitDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcForcePushPreview {
    pub repo: String,
    #[serde(default)]
    pub remote: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
}
message!(
    VcForcePushPreview,
    "vc.forcePushPreview",
    Query,
    ForcePushPreviewDto
);

/// F-08: fuerza el push solo con `--force-with-lease` y el hash remoto esperado.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForcePush {
    pub repo: String,
    pub remote: String,
    pub branch: String,
    /// Hash que debe seguir teniendo la rama remota; si cambió, git aborta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_remote: Option<String>,
}
message!(ForcePush, "vc.forcePush", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddRemote {
    pub repo: String,
    pub name: String,
    pub url: String,
    /// URL de push distinta de la de fetch; si falta, se usa `url`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push_url: Option<String>,
}
message!(AddRemote, "vc.remote.add", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameRemote {
    pub repo: String,
    pub from: String,
    pub to: String,
}
message!(RenameRemote, "vc.remote.rename", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetRemoteUrl {
    pub repo: String,
    pub name: String,
    pub fetch_url: String,
    /// URL de push; si falta, se iguala a la de fetch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push_url: Option<String>,
}
message!(SetRemoteUrl, "vc.remote.setUrl", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveRemote {
    pub repo: String,
    pub name: String,
}
message!(RemoveRemote, "vc.remote.remove", Command, ());

/// Guarda los cambios sin commit en el stash.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stash {
    pub repo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default)]
    pub include_untracked: bool,
}
message!(Stash, "vc.stash", Command, ());

/// F-09: entrada de `git stash list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StashDto {
    /// Posición en la pila (`stash@{index}`).
    pub index: u32,
    pub commit: String,
    /// Mensaje guardado, sin el prefijo `WIP on …`.
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// ISO 8601.
    pub date: String,
    /// #364: commit sobre el que se creó; con él el stash se dibuja en el grafo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcStashes {
    pub repo: String,
}
message!(VcStashes, "vc.stashes", Query, Vec<StashDto>);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcStashDiff {
    pub repo: String,
    pub index: u32,
}
message!(VcStashDiff, "vc.stashDiff", Query, String);

/// Recupera (y elimina) un stash; si no se indica índice, el último.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StashPop {
    pub repo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<u32>,
}
message!(StashPop, "vc.stashPop", Command, OperationOutcomeDto);

/// F-09: aplica un stash sin borrarlo de la pila.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StashApply {
    pub repo: String,
    pub index: u32,
}
message!(StashApply, "vc.stashApply", Command, OperationOutcomeDto);

/// F-09: borra un stash de la pila sin aplicarlo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StashDrop {
    pub repo: String,
    pub index: u32,
}
message!(StashDrop, "vc.stashDrop", Command, ());

// ───────────────────────────── Tags (F-10) ─────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcTags {
    pub repo: String,
}
message!(VcTags, "vc.tags", Query, Vec<TagInfoDto>);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcPublishedTags {
    pub repo: String,
}
message!(VcPublishedTags, "vc.publishedTags", Query, Vec<String>);

/// Crea un tag ligero (`message: None`) o anotado sobre `target`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTag {
    pub repo: String,
    pub name: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}
message!(CreateTag, "vc.createTag", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteTag {
    pub repo: String,
    pub name: String,
    /// `true` para borrar también en el remoto (`git push origin :refs/tags/<tag>`).
    #[serde(default)]
    pub remote: bool,
}
message!(DeleteTag, "vc.deleteTag", Command, ());

/// Publica uno o varios tags; `names` vacío se interpreta como «todos».
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushTags {
    pub repo: String,
    #[serde(default)]
    pub names: Vec<String>,
}
message!(PushTags, "vc.pushTags", Command, Vec<TagPushResultDto>);

// ───────────────────────────── Worktrees (F-16) ─────────────────────────────

/// Un worktree tal y como lo devuelve `git worktree list --porcelain`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeDto {
    pub path: String,
    pub head: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub is_main: bool,
    pub is_locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock_reason: Option<String>,
    pub is_prunable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prunable_reason: Option<String>,
    pub is_detached: bool,
    /// Archivos con cambios sin commit en ese worktree (indicador ● de F-16.1).
    pub dirty_count: u32,
    /// No se pudo leer `git status` (F-16.3/F-16.8): `dirty_count` no es fiable y el
    /// borrado exige forzar.
    #[serde(default)]
    pub status_unknown: bool,
    /// La carpeta no existe (p. ej. unidad desmontada, F-16.7): no se borra, se ofrece «Limpiar».
    #[serde(default)]
    pub is_offline: bool,
    /// Índice `0..8` de la paleta estable de worktrees (F-16.6).
    pub color: u8,
    /// `false` si el color se ha resuelto como default y aún no está guardado.
    pub color_persisted: bool,
}

/// Chip de color de un worktree en el grafo (el commit HEAD de cada worktree, F-16.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeChipDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub is_main: bool,
    /// Índice `0..8` de la paleta estable de worktrees.
    pub color: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorktreePathStateDto {
    Missing,
    Empty,
    Occupied,
}

/// Validación en vivo del wizard de creación (F-16.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeCreateValidationDto {
    pub valid: bool,
    pub branch_valid: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_error: Option<String>,
    pub path_valid: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_error: Option<String>,
    /// Ruta del worktree que ya tiene extraída la rama, para «Ir a ese worktree».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_in_use_path: Option<String>,
    pub suggested_path: String,
}

/// Datos que el wizard de borrado muestra antes de confirmar (F-16.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeDeletePreviewDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub dirty_files: Vec<FileChangeDto>,
    /// No se pudo leer `git status`: `dirty_files` puede estar incompleto y hay que forzar.
    #[serde(default)]
    pub status_unknown: bool,
    /// La rama está mergeada en el HEAD del worktree principal.
    pub branch_merged: bool,
    pub is_locked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrunableWorktreeDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcWorktrees {
    pub repo: String,
}
message!(VcWorktrees, "vc.worktrees", Query, Vec<WorktreeDto>);

/// Carpeta base efectiva de los worktrees de un repositorio (F-16.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeLocationDto {
    /// Base configurada en Ajustes para todos los repositorios.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_base: Option<String>,
    /// Override guardado solo para este repositorio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_base: Option<String>,
    /// Base que se usa para sugerir la carpeta.
    pub effective_base: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcWorktreeLocation {
    pub repo: String,
}
message!(
    VcWorktreeLocation,
    "vc.worktree.location",
    Query,
    WorktreeLocationDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcWorktreeSuggestedPath {
    pub repo: String,
    pub branch: String,
    /// F-16.7: base elegida en el wizard; si falta, se resuelve la efectiva.
    #[serde(default)]
    pub base: Option<String>,
}
message!(
    VcWorktreeSuggestedPath,
    "vc.worktree.suggestPath",
    Query,
    String
);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcValidateWorktreeCreate {
    pub repo: String,
    pub branch: String,
    #[serde(default)]
    pub from: Option<String>,
    pub path: String,
    pub create_branch: bool,
    /// F-16.7: base elegida en el wizard; si falta, se resuelve la efectiva.
    #[serde(default)]
    pub base: Option<String>,
}
message!(
    VcValidateWorktreeCreate,
    "vc.worktree.validateCreate",
    Query,
    WorktreeCreateValidationDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcWorktreeDeletePreview {
    pub repo: String,
    pub path: String,
}
message!(
    VcWorktreeDeletePreview,
    "vc.worktree.deletePreview",
    Query,
    WorktreeDeletePreviewDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcWorktreePrunePreview {
    pub repo: String,
}
message!(
    VcWorktreePrunePreview,
    "vc.worktree.prunePreview",
    Query,
    Vec<PrunableWorktreeDto>
);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateWorktree {
    pub repo: String,
    pub branch: String,
    #[serde(default)]
    pub from: Option<String>,
    pub path: String,
    pub create_branch: bool,
}
message!(CreateWorktree, "vc.worktree.create", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveWorktree {
    pub repo: String,
    pub path: String,
    pub force: bool,
    pub delete_branch: bool,
}
message!(RemoveWorktree, "vc.worktree.remove", Command, ());

/// F-16.8: elimina de una vez los worktrees secundarios confirmados (nunca el principal ni
/// el worktree `repo` desde el que se invoca). `paths` son las rutas que se mostraron en el resumen:
/// solo se borran esas y únicamente si siguen existiendo. Los bloqueados, los desconectados, los
/// que no dejan leer su estado y, sin `force`, los que tienen cambios sin commit se omiten;
/// las ramas se conservan. Emite una línea por worktree para el registro de la UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveAllWorktrees {
    pub repo: String,
    pub paths: Vec<String>,
    pub force: bool,
}
message!(RemoveAllWorktrees, "vc.worktree.removeAll", Command, ());

/// Fases que `RemoveWorktree` emite por streaming (F-16.3), para que la UI diga qué está haciendo:
/// borrar una carpeta con `vendor/` o `node_modules/` puede tardar minutos.
pub mod remove_worktree_phase {
    pub const CHECK: &str = "phase:check";
    pub const STATUS: &str = "phase:status";
    pub const MERGED: &str = "phase:merged";
    pub const REMOVE: &str = "phase:remove";
    pub const BRANCH: &str = "phase:branch";
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockWorktree {
    pub repo: String,
    pub path: String,
    #[serde(default)]
    pub reason: Option<String>,
}
message!(LockWorktree, "vc.worktree.lock", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnlockWorktree {
    pub repo: String,
    pub path: String,
}
message!(UnlockWorktree, "vc.worktree.unlock", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PruneWorktrees {
    pub repo: String,
}
message!(PruneWorktrees, "vc.worktree.prune", Command, ());

/// F-16.7: guarda (o quita) la carpeta base solo para un repositorio.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetWorktreeRepoBase {
    pub repo: String,
    /// `None` o vacío elimina el override y vuelve a la base global.
    #[serde(default)]
    pub base_dir: Option<String>,
}
message!(SetWorktreeRepoBase, "vc.worktree.setRepoBase", Command, ());

/// F-16.6: el usuario elige un color de la paleta para un worktree.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetWorktreeColor {
    pub repo: String,
    pub path: String,
    /// Índice de la paleta; el dominio lo normaliza de forma segura.
    pub color: u8,
}
message!(SetWorktreeColor, "vc.worktree.setColor", Command, ());

/// F-16.6: persiste el primer color libre de los worktrees que aún no tienen uno.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnsureWorktreeColors {
    pub repo: String,
}
message!(
    EnsureWorktreeColors,
    "vc.worktree.ensureColors",
    Command,
    ()
);

/// F-17.1: `git gc --prune=now` con progreso en streaming.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizeRepository {
    pub repo: String,
    /// `--aggressive`: reempaqueta con ventanas mayores (más lento, más compacto).
    #[serde(default)]
    pub aggressive: bool,
}
message!(OptimizeRepository, "vc.optimizeRepository", Command, ());

/// F-17.2: panel «Salud del repo» (tamaño, remotos obsoletos y worktrees huérfanos).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcRepoHealth {
    pub repo: String,
}
message!(VcRepoHealth, "vc.repoHealth", Query, RepoHealthDto);

/// F-17.2: histórico de tamaño (una muestra por día) de los últimos `days` días, del más antiguo
/// al más reciente.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcRepoSizeHistory {
    pub repo: String,
    pub days: u32,
}
message!(
    VcRepoSizeHistory,
    "vc.repoSizeHistory",
    Query,
    Vec<RepoSizeSampleDto>
);

/// F-17.2: mide el tamaño actual y guarda la muestra de hoy (como máximo una por día).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordRepoSizeSample {
    pub repo: String,
}
message!(
    RecordRepoSizeSample,
    "vc.repoSizeSample.record",
    Command,
    ()
);

/// F-17.3: verificación de integridad con progreso en streaming.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcFsck {
    pub repo: String,
}
message!(VcFsck, "vc.fsck", Query, FsckReportDto);

/// F-17.4: estado del mantenimiento programado (`git maintenance`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcMaintenanceStatus {
    pub repo: String,
}
message!(
    VcMaintenanceStatus,
    "vc.maintenanceStatus",
    Query,
    MaintenanceStatusDto
);

/// F-17.2: `git remote prune <remoto>` tras confirmar las ramas que se borrarán.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PruneRemote {
    pub repo: String,
    pub remote: String,
}
message!(PruneRemote, "vc.pruneRemote", Command, ());

/// F-17.2: ejecuta las tareas de `git maintenance run` una vez.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunMaintenance {
    pub repo: String,
}
message!(RunMaintenance, "vc.maintenanceRun", Command, ());

/// F-17.4: `git maintenance start` (registra el repo y programa tareas).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartMaintenance {
    pub repo: String,
}
message!(StartMaintenance, "vc.maintenanceStart", Command, ());

/// F-17.4: `git maintenance stop` (desregistra y detiene la programación).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StopMaintenance {
    pub repo: String,
}
message!(StopMaintenance, "vc.maintenanceStop", Command, ());

/// #329: borra un `index.lock` huérfano (p. ej. tras cancelar una operación) solo si no hay
/// ningún git vivo en el repositorio; si lo hay, falla con `git.lock-in-use`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearStaleLock {
    pub repo: String,
}
message!(ClearStaleLock, "vc.clearStaleLock", Command, ());

// ───────────────────────────── Integración de ramas (F-06) ─────────────────────────────

/// Estrategia de merge que el usuario elige en el wizard (F-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MergeStrategyDto {
    FfOnly,
    NoFf,
    Squash,
}

/// Tipo de reset: qué se conserva (F-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResetKindDto {
    Soft,
    Mixed,
    Hard,
}

/// Acción de un commit en el rebase interactivo visual (F-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RebaseActionDto {
    Pick,
    Reword,
    Squash,
    Fixup,
    Drop,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeCommitDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
}

/// Previsualización de un merge: commits que entran y conflictos previstos (F-06).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergePreviewDto {
    pub source: String,
    pub target: String,
    pub commits: Vec<MergeCommitDto>,
    pub conflicted_files: Vec<String>,
    /// El destino es ancestro del origen: `--ff-only` funcionaría.
    pub fast_forward: bool,
    /// El origen ya está contenido en el destino.
    pub already_up_to_date: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RebaseCommitDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
    pub author_email: String,
    /// ISO 8601
    pub date: String,
    /// Mensaje completo, prefijado para el campo de reword.
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RebasePlanStepDto {
    pub hash: String,
    pub action: RebaseActionDto,
    /// Nuevo mensaje para `reword`; si falta, se conserva el original.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Commits `upstream..HEAD` que se pueden reordenar y reescribir (F-06).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RebasePreviewDto {
    pub upstream: String,
    pub commits: Vec<RebaseCommitDto>,
}

/// Estado de una operación que puede quedar en curso por conflictos (F-06/F-07).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationOutcomeDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<RepoOperation>,
    pub in_progress: bool,
    pub conflicted_files: Vec<String>,
    /// Mensaje legible para el toast (p. ej. «Merge completado» o «Conflicto en 2 archivos»).
    pub message: String,
}

// ───────────────────────────── Conflictos (F-07) ─────────────────────────────

/// Tipo de segmento del archivo con conflictos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConflictSegmentKindDto {
    Text,
    Conflict,
}

/// Segmento del archivo: texto de contexto o una referencia a un bloque.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictSegmentDto {
    pub kind: ConflictSegmentKindDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<u32>,
}

/// Un bloque en conflicto listo para el editor de tres paneles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictBlockDto {
    pub index: u32,
    pub start_line: u32,
    pub end_line: u32,
    pub ours: String,
    pub theirs: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    pub ours_label: String,
    pub theirs_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_label: Option<String>,
    /// Texto original del bloque con sus marcadores.
    pub raw: String,
}

/// Archivo con conflictos parseado desde el árbol de trabajo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictFileDto {
    pub path: String,
    pub diff3: bool,
    /// Quedan marcadores `<<<<<<<`/`=======`/`>>>>>>>` (o `|||||||` en diff3).
    pub has_markers: bool,
    /// Huella del contenido leído; evita guardar sobre un archivo que cambió.
    pub fingerprint: String,
    pub blocks: Vec<ConflictBlockDto>,
    pub segments: Vec<ConflictSegmentDto>,
}

/// Elección de resolución de un bloque.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictChoiceKindDto {
    Ours,
    Theirs,
    BothOursFirst,
    BothTheirsFirst,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictChoiceDto {
    pub kind: ConflictChoiceKindDto,
    /// Obligatorio solo para `custom`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictBlockResolutionDto {
    pub block: u32,
    pub choice: ConflictChoiceDto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcConflictFile {
    pub repo: String,
    pub path: String,
}
message!(VcConflictFile, "vc.conflictFile", Query, ConflictFileDto);

/// Guarda bloques resueltos o un contenido completo propuesto (F-07.2/F-07.3).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveConflictResolution {
    pub repo: String,
    pub path: String,
    pub fingerprint: String,
    /// Resoluciones por bloque; los bloques ausentes conservan sus marcadores.
    #[serde(default)]
    pub resolutions: Vec<ConflictBlockResolutionDto>,
    /// Contenido completo ya resuelto (p. ej. propuesta de IA para el archivo entero).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full_content: Option<String>,
}
message!(SaveConflictResolution, "vc.conflict.save", Command, ());

/// `git add` solo si ya no quedan marcadores (F-07.5).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkConflictResolved {
    pub repo: String,
    pub path: String,
}
message!(
    MarkConflictResolved,
    "vc.conflict.markResolved",
    Command,
    ()
);

/// F-07.6: posición del commit que se aplica en una operación de varios pasos («commit 3/7»).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationStepDto {
    pub current: u32,
    pub total: u32,
}

/// F-07.6: archivo pendiente del Conflict Wizard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictSessionFileDto {
    pub path: String,
    /// Bloques `<<<<<<<`…`>>>>>>>` que quedan en el árbol de trabajo.
    pub blocks: u32,
    /// Quedan marcadores; mientras sea `true` no se puede marcar resuelto (F-07.5).
    pub has_markers: bool,
}

/// F-07.6: resumen de la operación detenida por conflictos para el Conflict Wizard.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictSessionDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<RepoOperation>,
    /// Rama actual o, en un rebase, la rama que se está reescribiendo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Lado «nuestro» (`HEAD`): la rama actual o, en un rebase, la base nueva.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ours: Option<String>,
    /// Lado «suyo»: la rama que entra en un merge o el commit que se aplica.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theirs: Option<String>,
    /// Asunto del commit que se aplica (rebase, cherry-pick, revert, am).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<OperationStepDto>,
    /// En un rebase «nuestro» es la base y «suyo» tu commit: al revés que en un merge.
    pub sides_swapped: bool,
    /// La operación admite «Saltar» este commit.
    pub can_skip: bool,
    pub files: Vec<ConflictSessionFileDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcConflictSession {
    pub repo: String,
}
message!(
    VcConflictSession,
    "vc.conflictSession",
    Query,
    ConflictSessionDto
);

/// F-07.6: diff de `HEAD` al resultado del árbol de trabajo para revisar antes de marcar.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcConflictResultDiff {
    pub repo: String,
    pub path: String,
}
message!(VcConflictResultDiff, "vc.conflictResultDiff", Query, String);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcMergePreview {
    pub repo: String,
    pub source: String,
    pub target: String,
}
message!(VcMergePreview, "vc.mergePreview", Query, MergePreviewDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Merge {
    pub repo: String,
    pub source: String,
    pub target: String,
    pub strategy: MergeStrategyDto,
}
message!(Merge, "vc.merge", Command, OperationOutcomeDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcRebasePreview {
    pub repo: String,
    pub upstream: String,
}
message!(VcRebasePreview, "vc.rebasePreview", Query, RebasePreviewDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rebase {
    pub repo: String,
    pub upstream: String,
    pub plan: Vec<RebasePlanStepDto>,
}
message!(Rebase, "vc.rebase", Command, OperationOutcomeDto);

/// Validación del plan de rebase con las mismas reglas de dominio que la ejecución (F-06).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcValidateRebasePlan {
    pub plan: Vec<RebasePlanStepDto>,
}
message!(
    VcValidateRebasePlan,
    "vc.validateRebasePlan",
    Query,
    ValidationDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CherryPick {
    pub repo: String,
    pub hashes: Vec<String>,
    /// Aplica los cambios sin crear commit.
    #[serde(default)]
    pub no_commit: bool,
}
message!(CherryPick, "vc.cherryPick", Command, OperationOutcomeDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Revert {
    pub repo: String,
    pub hashes: Vec<String>,
    #[serde(default)]
    pub no_commit: bool,
    /// Mensaje personalizado (solo si se crea el commit en un único paso).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}
message!(Revert, "vc.revert", Command, OperationOutcomeDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reset {
    pub repo: String,
    pub target: String,
    pub kind: ResetKindDto,
    /// Auditoría #414 («lease»): HEAD que mostró la vista previa. Si HEAD cambió desde entonces,
    /// el reset se rechaza en lugar de mover la rama a ciegas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_head: Option<String>,
}
message!(Reset, "vc.reset", Command, OperationOutcomeDto);

/// F-06 (#279): qué cambiaría al hacer `git reset` a un destino, antes de confirmarlo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetPreviewDto {
    /// Hash completo al que se resuelve el destino.
    pub target: String,
    pub short_target: String,
    /// Asunto del commit destino.
    #[serde(default)]
    pub target_summary: String,
    /// Hash actual de HEAD.
    pub head: String,
    /// Rama actual; `None` con HEAD separado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// El destino ya es HEAD: el reset no mueve la rama.
    #[serde(default)]
    pub same_as_head: bool,
    /// Commits que salen de la rama (en HEAD pero no en el destino).
    #[serde(default)]
    pub leaving: Vec<RecoverCommitDto>,
    #[serde(default)]
    pub leaving_more: bool,
    /// Commits que entran en la rama (en el destino pero no en HEAD).
    #[serde(default)]
    pub entering: Vec<RecoverCommitDto>,
    #[serde(default)]
    pub entering_more: bool,
    /// Archivos con cambios sin commit (preparados o no); `--hard` los descarta.
    #[serde(default)]
    pub uncommitted: Vec<String>,
    /// Hay un rebase, merge… a medias: no se puede hacer reset.
    #[serde(default)]
    pub in_progress: bool,
}

/// F-06 (#279): vista previa del wizard de reset (no muta nada).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcResetPreview {
    pub repo: String,
    pub target: String,
}
message!(VcResetPreview, "vc.resetPreview", Query, ResetPreviewDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContinueOperation {
    pub repo: String,
}
message!(
    ContinueOperation,
    "vc.operation.continue",
    Command,
    OperationOutcomeDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbortOperation {
    pub repo: String,
}
message!(
    AbortOperation,
    "vc.operation.abort",
    Command,
    OperationOutcomeDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkipOperation {
    pub repo: String,
}
message!(
    SkipOperation,
    "vc.operation.skip",
    Command,
    OperationOutcomeDto
);

// ───────────────────────────── Reflog y deshacer (F-25) ─────────────────────────────

/// F-25.1: acción de una entrada del reflog, deducida de su mensaje.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReflogActionDto {
    Commit,
    Amend,
    Checkout,
    Reset,
    Rebase,
    Merge,
    Pull,
    CherryPick,
    Revert,
    Branch,
    Clone,
    Other,
}

/// F-25.1: una entrada de `git reflog`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReflogEntryDto {
    /// Selector estable de git, p. ej. `HEAD@{3}`.
    pub selector: String,
    pub hash: String,
    pub short_hash: String,
    pub action: ReflogActionDto,
    /// Mensaje sin el prefijo de la acción (p. ej. `moving from main to dev`).
    pub message: String,
    /// ISO 8601.
    pub date: String,
}

/// F-25.1: reflog de una referencia (por defecto `HEAD`), más reciente primero.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcReflog {
    pub repo: String,
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}
message!(VcReflog, "vc.reflog", Query, Vec<ReflogEntryDto>);

/// F-25.1: lleva HEAD (`reset --keep`) o una rama que no es la actual (`branch -f`) a `target`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreRef {
    pub repo: String,
    pub target: String,
    /// Rama a mover; `None` o la rama actual = HEAD.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}
message!(RestoreRef, "vc.restoreRef", Command, ());

/// F-25.3: diff de una entrada del reflog o de un commit perdido.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefDiffDto {
    pub target: String,
    /// Diff unificado (`git diff HEAD <target>` o `git show <target>`).
    pub patch: String,
    /// El diff era más largo y se ha recortado.
    #[serde(default)]
    pub truncated: bool,
}

/// F-25.3: diff entre el estado actual (HEAD) y `target`, o solo los cambios del propio commit.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcRefDiff {
    pub repo: String,
    pub target: String,
    /// `true` = cambios que introduce el commit (`git show`); `false` = de HEAD a `target`.
    #[serde(default)]
    pub own_changes: bool,
}
message!(VcRefDiff, "vc.refDiff", Query, RefDiffDto);

/// F-25.4: commits que ya no alcanza ninguna rama ni tag (`git fsck`), más recientes primero.
/// Reutiliza `LostCommitDto` (F-08).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcLostCommits {
    pub repo: String,
}
message!(VcLostCommits, "vc.lostCommits", Query, Vec<LostCommitDto>);

/// F-25.5: `git reflog expire --all` con la antigüedad indicada (`0` = todo).
///
/// `confirm` debe ser el nombre de la carpeta del repositorio (confirmación escrita).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpireReflog {
    pub repo: String,
    pub days: u32,
    pub confirm: String,
}
message!(ExpireReflog, "vc.reflog.expire", Command, ());

/// F-25.7: una regla de caducidad del reflog (`gc.reflogExpire` o `gc.reflogExpireUnreachable`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReflogExpiryRuleDto {
    /// Valor efectivo tal como lo entiende git (`90.days`, `never`…).
    pub value: String,
    /// Días que se conservan las entradas; `None` si nunca caducan o no se puede interpretar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days: Option<u32>,
    /// `never`/`false`: las entradas no caducan.
    #[serde(default)]
    pub never: bool,
    /// No está configurada: es el valor por defecto de git.
    #[serde(default)]
    pub is_default: bool,
}

/// F-25.7: política de caducidad del reflog del repositorio.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReflogExpiryDto {
    /// Entradas alcanzables desde alguna referencia (por defecto 90 días).
    pub reachable: ReflogExpiryRuleDto,
    /// Entradas que ya no alcanza ninguna rama (por defecto 30 días).
    pub unreachable: ReflogExpiryRuleDto,
}

/// F-25.7: lee `gc.reflogExpire` y `gc.reflogExpireUnreachable` (no muta nada).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcReflogExpiry {
    pub repo: String,
}
message!(VcReflogExpiry, "vc.reflog.expiry", Query, ReflogExpiryDto);

/// F-25.8: commit que entra o sale de la rama al recuperar un estado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoverCommitDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
    /// ISO 8601.
    pub date: String,
}

/// F-25.8: qué cambiaría al llevar HEAD a otro estado del reflog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoverPreviewDto {
    /// Hash completo del estado que se recupera.
    pub target: String,
    pub short_target: String,
    /// Hash actual de HEAD.
    pub head: String,
    /// Rama actual; `None` con HEAD separado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// El estado ya es el actual: no hay nada que recuperar.
    #[serde(default)]
    pub same_as_head: bool,
    /// Archivos que difieren entre HEAD y el estado recuperado (`+/−`).
    #[serde(default)]
    pub files: Vec<CommitFileDto>,
    #[serde(default)]
    pub files_more: bool,
    /// Commits que dejarían de estar en la rama (en HEAD pero no en el estado).
    #[serde(default)]
    pub leaving: Vec<RecoverCommitDto>,
    #[serde(default)]
    pub leaving_more: bool,
    /// Commits que vuelven a la rama (en el estado pero no en HEAD).
    #[serde(default)]
    pub returning: Vec<RecoverCommitDto>,
    #[serde(default)]
    pub returning_more: bool,
    /// Archivos con cambios sin commit (preparados o no).
    #[serde(default)]
    pub dirty: Vec<String>,
    /// Hay un rebase, merge… a medias: no se puede recuperar.
    #[serde(default)]
    pub in_progress: bool,
    /// Nombre libre propuesto para la rama de seguridad.
    pub suggested_backup: String,
}

/// F-25.8: vista previa de «Recuperar estado».
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcRecoverPreview {
    pub repo: String,
    pub target: String,
}
message!(
    VcRecoverPreview,
    "vc.recoverPreview",
    Query,
    RecoverPreviewDto
);

/// F-25.8: crea (opcional) una rama de seguridad en HEAD y hace `git reset --<tipo> <target>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoverState {
    pub repo: String,
    pub target: String,
    pub kind: ResetKindDto,
    /// Rama que se crea en el HEAD actual antes del reset; `None` = sin rama de seguridad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_branch: Option<String>,
}
message!(
    RecoverState,
    "vc.recoverState",
    Command,
    OperationOutcomeDto
);

/// F-25.2: operación de historia hecha desde Arka y registrada en el diario.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum JournalOperationDto {
    Commit,
    Amend,
    Reset,
    Rebase,
    Merge,
    Checkout,
    DeleteBranch,
    Restore,
}

/// F-25.2: entrada del diario de operaciones con el estado previo de la referencia afectada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntryDto {
    pub id: u64,
    pub operation: JournalOperationDto,
    /// ISO 8601.
    pub at: String,
    /// Detalle legible (destino del reset, rama borrada…).
    pub description: String,
    /// Rama afectada, si la hay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

/// F-25.2: cómo se deshace la operación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UndoActionDto {
    /// `git reset --soft <antes>`: deshace un commit/amend conservando los cambios preparados.
    ResetSoft,
    /// `git reset --keep <antes>`: conserva los cambios locales y aborta si chocarían.
    ResetKeep,
    /// `git checkout <ref anterior>`.
    Checkout,
    /// `git branch <rama> <último hash>`.
    RecreateBranch,
    /// `git branch -f <rama> <antes>` (rama que no es la actual).
    MoveBranch,
}

/// F-25.2: motivo por el que no es seguro deshacer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UndoBlockDto {
    NothingToUndo,
    OperationInProgress,
    Conflicts,
    /// HEAD o la rama han cambiado después de la operación.
    HeadMoved,
    BranchExists,
    InitialCommit,
}

/// F-25.2: aviso que el wizard muestra antes de confirmar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum UndoWarningDto {
    /// Hay cambios sin commit: `--keep` los conserva, pero git abortará si chocan.
    DirtyTree,
    /// El merge cambió de rama antes de integrar; deshacer no vuelve a la rama de origen.
    BranchSwitchKept,
}

/// F-25.2: plan calculado por el dominio para deshacer la última operación.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoPlanDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<JournalEntryDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<UndoActionDto>,
    /// Hash o referencia a la que se vuelve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Comando git equivalente, para la vista previa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default)]
    pub warnings: Vec<UndoWarningDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked: Option<UndoBlockDto>,
}

/// F-25.2: qué se desharía ahora (no muta nada).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcUndoPreview {
    pub repo: String,
}
message!(VcUndoPreview, "vc.undoPreview", Query, UndoPlanDto);

/// F-25.2: deshace la entrada `entry_id`, que debe seguir siendo la última sin deshacer.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoLastOperation {
    pub repo: String,
    pub entry_id: u64,
}
message!(UndoLastOperation, "vc.undo", Command, ());

// ───────────────────────────── Submódulos y Git LFS (F-26) ─────────────────────────────

/// F-26.1: estado de un submódulo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SubmoduleStateDto {
    Uninitialized,
    UpToDate,
    /// Cambios dentro del submódulo (archivos modificados o sin seguimiento).
    Modified,
    /// El commit actual no es el que espera el repositorio.
    CommitDiffers,
    Conflict,
}

/// F-26.1: submódulo con su URL, commit esperado y actual.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmoduleDto {
    pub name: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Commit registrado en el repositorio (índice).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_commit: Option<String>,
    /// Commit en el que está el submódulo; `None` si no está inicializado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_commit: Option<String>,
    pub state: SubmoduleStateDto,
    /// F-26.3: rama configurada en `.gitmodules` (`submodule.<n>.branch`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// F-26.3: commits del submódulo por delante de su rama remota (según el último fetch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ahead: Option<u32>,
    /// F-26.3: commits de la rama remota que el submódulo aún no tiene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behind: Option<u32>,
    /// F-26.3: nivel de anidamiento (0 = submódulo del repositorio; 1 = submódulo de un submódulo…).
    #[serde(default)]
    pub depth: u32,
    /// F-26.8: hay archivos modificados o sin seguimiento dentro del submódulo.
    #[serde(default)]
    pub dirty: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcSubmodules {
    pub repo: String,
}
message!(VcSubmodules, "vc.submodules", Query, Vec<SubmoduleDto>);

/// F-26.1: `git submodule update --init --recursive [-- <ruta>]` (streaming de progreso).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateSubmodules {
    pub repo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}
message!(UpdateSubmodules, "vc.submodules.update", Command, ());

/// F-26.1: `git submodule sync --recursive [-- <ruta>]` (copia la URL de `.gitmodules`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncSubmodules {
    pub repo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}
message!(SyncSubmodules, "vc.submodules.sync", Command, ());

/// F-26.4: vista previa de `git submodule add` con el destino validado.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmoduleAddPreviewDto {
    /// Ruta normalizada (relativa a la raíz, sin `/` final).
    pub path: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Comando equivalente.
    pub command: String,
    /// Ya existe algo en esa ruta (en disco o en el índice): no se puede añadir.
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcSubmoduleAddPreview {
    pub repo: String,
    pub url: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}
message!(
    VcSubmoduleAddPreview,
    "vc.submodules.addPreview",
    Query,
    SubmoduleAddPreviewDto
);

/// F-26.4: `git submodule add [-b <rama>] -- <url> <ruta>` (streaming). No hace commit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddSubmodule {
    pub repo: String,
    pub url: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}
message!(AddSubmodule, "vc.submodules.add", Command, ());

/// F-26.5: pasos que se ejecutarán al quitar un submódulo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmoduleRemovePreviewDto {
    pub path: String,
    pub name: String,
    /// Comandos equivalentes, en orden.
    pub commands: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcSubmoduleRemovePreview {
    pub repo: String,
    pub path: String,
    /// Conservar los archivos del submódulo en disco (solo se deja de registrar).
    #[serde(default)]
    pub keep_files: bool,
    /// No tocar `.gitmodules` (la entrada queda; se puede quitar a mano después).
    #[serde(default)]
    pub keep_gitmodules: bool,
}
message!(
    VcSubmoduleRemovePreview,
    "vc.submodules.removePreview",
    Query,
    SubmoduleRemovePreviewDto
);

/// F-26.5: quita un submódulo. `confirm` debe ser exactamente su ruta (confirmación escrita).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveSubmodule {
    pub repo: String,
    pub path: String,
    #[serde(default)]
    pub keep_files: bool,
    #[serde(default)]
    pub keep_gitmodules: bool,
    pub confirm: String,
}
message!(RemoveSubmodule, "vc.submodules.remove", Command, ());

/// F-26.6: commit del rango que traería «Actualizar al remoto».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmoduleCommitDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
}

/// F-26.6: rango entre el commit actual del submódulo y su rama remota (último fetch).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmoduleRemotePreviewDto {
    pub path: String,
    /// Referencia remota usada (`origin/main`, `origin/HEAD`).
    pub upstream: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// Commits que se incorporarían (más recientes primero, 50 como máximo).
    #[serde(default)]
    pub commits: Vec<SubmoduleCommitDto>,
    /// Hay más commits de los que se muestran.
    #[serde(default)]
    pub more: bool,
    /// Comando que se ejecutará.
    pub command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcSubmoduleRemotePreview {
    pub repo: String,
    pub path: String,
}
message!(
    VcSubmoduleRemotePreview,
    "vc.submodules.remotePreview",
    Query,
    SubmoduleRemotePreviewDto
);

/// F-26.6: `git submodule update --remote -- <ruta>` (streaming). El nuevo puntero queda sin commit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateSubmoduleRemote {
    pub repo: String,
    pub path: String,
}
message!(
    UpdateSubmoduleRemote,
    "vc.submodules.updateRemote",
    Command,
    ()
);

/// F-26.2: archivo rastreado por LFS.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsFileDto {
    pub path: String,
    /// F-26.12: OID completo (`sha256`).
    pub oid: String,
    /// `false` = en el árbol solo está el puntero (falta `git lfs pull`).
    pub downloaded: bool,
    /// F-26.9: tamaño del objeto (`git lfs ls-files -s`), en bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// F-26.12: el objeto ya está en `.git/lfs` (tras `git lfs fetch`); solo con `--json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached: Option<bool>,
}

/// F-26.9: tipo de archivo para el desglose de Git LFS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LfsCategoryDto {
    Images,
    Media,
    Binaries,
    Other,
}

/// F-26.9: archivos y bytes de una categoría.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsBreakdownDto {
    pub category: LfsCategoryDto,
    pub files: u32,
    pub bytes: u64,
}

/// F-26.2: uso de Git LFS en el repositorio.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsStatusDto {
    /// `.gitattributes` declara `filter=lfs`.
    pub uses_lfs: bool,
    /// `git lfs` está disponible.
    pub installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default)]
    pub patterns: Vec<String>,
    #[serde(default)]
    pub files: Vec<LfsFileDto>,
    /// F-26.14: el filtro y los hooks de LFS están activos en este repositorio (`git lfs install`).
    #[serde(default)]
    pub hooks_installed: bool,
    /// F-26.9: suma de los tamaños conocidos.
    #[serde(default)]
    pub total_bytes: u64,
    /// F-26.9: desglose por tipo (solo categorías con archivos, de mayor a menor).
    #[serde(default)]
    pub breakdown: Vec<LfsBreakdownDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcLfsStatus {
    pub repo: String,
}
message!(VcLfsStatus, "vc.lfs.status", Query, LfsStatusDto);

/// F-26.2: `git lfs pull` (streaming de progreso).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LfsPull {
    pub repo: String,
    /// F-26.13: solo esta ruta (`--include=<ruta>`); sin ella, todos los objetos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include: Option<String>,
}
message!(LfsPull, "vc.lfs.pull", Command, ());

/// F-26.13: `git lfs fetch` (descarga a `.git/lfs` sin tocar el árbol; streaming de progreso).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LfsFetch {
    pub repo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include: Option<String>,
}
message!(LfsFetch, "vc.lfs.fetch", Command, ());

/// F-26.14: problema que informa `git lfs fsck`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsFsckIssueDto {
    /// `objects` o `pointer`.
    pub scope: String,
    /// `corruptObject`, `openError`, `nonCanonicalPointer`, `unexpectedGitObject`…
    pub kind: String,
    pub detail: String,
}

/// F-26.14: resultado de la comprobación de integridad.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsFsckDto {
    pub ok: bool,
    #[serde(default)]
    pub issues: Vec<LfsFsckIssueDto>,
    /// Salida de `git lfs fsck` (recortada).
    #[serde(default)]
    pub output: String,
}

/// F-26.14: `git lfs fsck --dry-run` (no mueve los objetos dañados: no muta).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcLfsFsck {
    pub repo: String,
}
message!(VcLfsFsck, "vc.lfs.fsck", Query, LfsFsckDto);

/// F-26.10: archivo grande que convendría llevar a Git LFS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LargeFileDto {
    pub path: String,
    pub size: u64,
    /// `true` = ya está en el último commit; `false` = archivo nuevo sin seguimiento.
    pub tracked: bool,
    /// Patrón de LFS recomendado (`*.psd` o la propia ruta si no tiene extensión).
    pub pattern: String,
}

/// F-26.10: patrón recomendado con los archivos que cubriría.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsSuggestionDto {
    pub pattern: String,
    pub files: u32,
    pub bytes: u64,
}

/// F-26.10: detector de archivos grandes fuera de LFS.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LargeFilesDto {
    pub threshold_bytes: u64,
    /// Más grandes primero (100 como máximo).
    #[serde(default)]
    pub files: Vec<LargeFileDto>,
    #[serde(default)]
    pub more: bool,
    #[serde(default)]
    pub suggestions: Vec<LfsSuggestionDto>,
}

/// F-26.10: archivos del último commit y nuevos sin seguimiento que superan el umbral (no muta).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcLargeFiles {
    pub repo: String,
    /// Umbral en MB (por defecto 10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold_mb: Option<u32>,
}
message!(VcLargeFiles, "vc.lfs.largeFiles", Query, LargeFilesDto);

/// F-26.11: vista previa de «Configurar LFS» (patrones validados y comandos).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsTrackPreviewDto {
    #[serde(default)]
    pub install: bool,
    /// Patrones nuevos que se añadirán (sin los que ya estaban).
    #[serde(default)]
    pub track: Vec<String>,
    /// Patrones que se dejarán de gestionar.
    #[serde(default)]
    pub untrack: Vec<String>,
    /// Patrones pedidos que ya estaban en `.gitattributes`.
    #[serde(default)]
    pub already: Vec<String>,
    /// Comandos equivalentes, en orden.
    #[serde(default)]
    pub commands: Vec<String>,
    /// `git-lfs` está instalado (si no, no se puede confirmar).
    #[serde(default)]
    pub lfs_installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcLfsTrackPreview {
    pub repo: String,
    #[serde(default)]
    pub install: bool,
    #[serde(default)]
    pub track: Vec<String>,
    #[serde(default)]
    pub untrack: Vec<String>,
}
message!(
    VcLfsTrackPreview,
    "vc.lfs.trackPreview",
    Query,
    LfsTrackPreviewDto
);

/// F-26.11: `git lfs install --local` (opcional) y `git lfs track/untrack`. Solo cambia `.gitattributes`
/// y la configuración local; no hace commit ni migra archivos ya confirmados.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigureLfs {
    pub repo: String,
    #[serde(default)]
    pub install: bool,
    #[serde(default)]
    pub track: Vec<String>,
    #[serde(default)]
    pub untrack: Vec<String>,
}
message!(ConfigureLfs, "vc.lfs.configure", Command, ());

// ───────────────────────────── Ignorar desde Cambios (F-27) ─────────────────────────────

/// F-27: qué regla generar a partir de una ruta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IgnoreKindDto {
    /// Solo ese archivo o carpeta (`/ruta`).
    File,
    /// Todos los `*.ext` del repositorio.
    Extension,
    /// La carpeta que lo contiene (`/carpeta/`).
    Folder,
}

/// F-27: dónde se escribe la regla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IgnoreTargetDto {
    /// `.gitignore` de la raíz (se comparte con el equipo al hacer commit).
    Gitignore,
    /// `.git/info/exclude` (solo en este clon).
    Exclude,
    /// F-27.2: `.gitignore` de la carpeta que contiene lo que se ignora (regla relativa a ella).
    FolderGitignore,
}

/// F-27.2: regla que ya ignora una ruta (`git check-ignore -v`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IgnoreRuleDto {
    /// Archivo de la regla (`.gitignore`, `web/.gitignore`, `.git/info/exclude`, global…).
    pub file: String,
    pub line: u32,
    pub pattern: String,
}

/// F-27: vista previa de la regla antes de confirmar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IgnorePreviewDto {
    /// Línea que se añadirá.
    pub pattern: String,
    /// Archivo destino relativo a la raíz (`.gitignore`, `.git/info/exclude`).
    pub file: String,
    /// La regla ya existe: no se añade nada.
    pub already_present: bool,
    /// La ruta ya está bajo seguimiento: ignorarla no basta sin `git rm --cached`.
    pub tracked: bool,
    /// Ruta a la que se aplicaría `git rm --cached -r` (el archivo o la carpeta).
    pub affected: String,
    /// F-27.2: la ruta ya está ignorada por esta regla.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignored_by: Option<IgnoreRuleDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcIgnorePreview {
    pub repo: String,
    pub path: String,
    pub kind: IgnoreKindDto,
    pub target: IgnoreTargetDto,
}
message!(
    VcIgnorePreview,
    "vc.ignore.preview",
    Query,
    IgnorePreviewDto
);

/// F-27: añade la regla (si no estaba) y, con `untrack`, `git rm --cached -r -- <ruta>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IgnorePath {
    pub repo: String,
    pub path: String,
    pub kind: IgnoreKindDto,
    pub target: IgnoreTargetDto,
    #[serde(default)]
    pub untrack: bool,
}
message!(IgnorePath, "vc.ignore.add", Command, ());

// ───────────────────────────── Hooks de git (F-29) ─────────────────────────────

/// F-29.1: herramienta que gestiona un hook (detectada por `core.hooksPath`, archivos o contenido).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HookManagerDto {
    Husky,
    Lefthook,
    PreCommit,
    /// Instalado por Arka (hook de ejemplo).
    Arka,
}

/// F-29.1: última ejecución conocida de un hook (a mano o al fallar una operación).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookRunDto {
    pub hook: String,
    pub exit_code: i32,
    #[serde(default)]
    pub stdout: String,
    #[serde(default)]
    pub stderr: String,
    #[serde(default)]
    pub duration_ms: u64,
    /// `true` = `git hook run`; `false` = script ejecutado directamente (git < 2.36).
    #[serde(default)]
    pub via_git: bool,
    /// Instante RFC 3339.
    #[serde(default)]
    pub at: String,
}

/// F-29.1: un hook del repositorio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookDto {
    pub name: String,
    /// Ruta absoluta del archivo (la del renombrado `.disabled` si está inactivo).
    pub path: String,
    /// Tiene su nombre canónico (no está desactivado con `.disabled`).
    pub active: bool,
    /// Tiene permiso de ejecución (git ignora los hooks no ejecutables).
    pub executable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manager: Option<HookManagerDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run: Option<HookRunDto>,
}

/// F-29.1: hooks del repositorio y dónde los busca git.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HooksDto {
    /// Carpeta efectiva de hooks (`.git/hooks` o `core.hooksPath`).
    pub dir: String,
    /// Valor de `core.hooksPath` si está configurado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hooks_path: Option<String>,
    /// Herramientas detectadas en el repositorio.
    #[serde(default)]
    pub managers: Vec<HookManagerDto>,
    pub hooks: Vec<HookDto>,
    /// git ≥ 2.36: «Ejecutar ahora» usa `git hook run`.
    #[serde(default)]
    pub git_hook_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcHooks {
    pub repo: String,
}
message!(VcHooks, "vc.hooks", Query, HooksDto);

/// F-29.3: contenido de un hook en solo lectura.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookContentDto {
    pub name: String,
    pub path: String,
    pub content: String,
    /// El archivo era mayor que el límite y se muestra recortado.
    #[serde(default)]
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcHookContent {
    pub repo: String,
    pub name: String,
}
message!(VcHookContent, "vc.hooks.content", Query, HookContentDto);

/// F-29.3: activa o desactiva un hook renombrándolo (`<hook>` ↔ `<hook>.disabled`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetHookEnabled {
    pub repo: String,
    pub name: String,
    pub enabled: bool,
}
message!(SetHookEnabled, "vc.hooks.setEnabled", Command, ());

/// F-29.3: ejecuta un hook a mano (sin lanzar la operación git que lo contiene).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunHook {
    pub repo: String,
    pub name: String,
    /// Mensaje de prueba para `commit-msg` / `prepare-commit-msg` (se pasa en un archivo temporal).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}
message!(RunHook, "vc.hooks.run", Command, HookRunDto);

/// F-29.3: instala el hook de ejemplo de Arka (`commit-msg` con Conventional Commits) sin pisar nada.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallSampleHook {
    pub repo: String,
}
message!(InstallSampleHook, "vc.hooks.installSample", Command, ());
// ───────────────────────────── Firmas de commits y tags (F-31) ─────────────────────────────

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

// ───────────────────────────── Comparar refs (F-30) ─────────────────────────────

/// F-30: relación entre la ref «base» y la «comparada».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CompareStateDto {
    /// Apuntan al mismo commit.
    Identical,
    /// La base es ancestro de la comparada: `merge --ff-only` de la comparada en la base funciona.
    FastForward,
    /// La comparada ya está contenida en la base (solo la base tiene commits propios).
    Behind,
    /// Las dos tienen commits que la otra no tiene.
    Diverged,
}

/// F-30: commit exclusivo de uno de los lados.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareCommitDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
    pub author_email: String,
    /// ISO 8601.
    pub date: String,
    /// Rutas que tocó el commit (para filtrar el diff por autor).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

/// F-30: resumen de la comparación y diff agregado (`base...comparada`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefsComparisonDto {
    pub base: String,
    pub compared: String,
    pub base_hash: String,
    pub compared_hash: String,
    /// `None` si las historias no tienen ancestro común.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_base: Option<String>,
    /// Commits de la comparada que no están en la base.
    pub ahead: u32,
    /// Commits de la base que no están en la comparada.
    pub behind: u32,
    pub state: CompareStateDto,
    pub ahead_commits: Vec<CompareCommitDto>,
    pub behind_commits: Vec<CompareCommitDto>,
    /// Diff agregado desde el merge base hasta la comparada.
    pub files: Vec<CommitFileDto>,
    /// Rutas que cambió la base desde el merge base («cambiados en ambos lados»).
    #[serde(default)]
    pub base_paths: Vec<String>,
    /// Las listas de commits se recortaron al límite.
    #[serde(default)]
    pub truncated: bool,
}

/// F-30: compara dos ramas, tags o commits.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcCompareRefs {
    pub repo: String,
    pub base: String,
    pub compared: String,
}
message!(VcCompareRefs, "vc.compareRefs", Query, RefsComparisonDto);

/// F-30: diff unificado de un archivo en la comparación (`git diff base...comparada -- ruta`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcCompareFileDiff {
    pub repo: String,
    pub base: String,
    pub compared: String,
    pub path: String,
}
message!(VcCompareFileDiff, "vc.compareFileDiff", Query, String);

/// F-27.3: contenido de un `.gitignore` / `.gitattributes` para el editor.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RulesFileDto {
    /// Ruta relativa a la raíz.
    pub file: String,
    /// Texto exacto (comentarios y líneas en blanco incluidos); vacío si no existe.
    pub content: String,
    /// El archivo existe; si no, guardarlo lo crea.
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcRulesFile {
    pub repo: String,
    /// `.gitignore`, `web/.gitignore`, `.gitattributes`…
    pub file: String,
}
message!(VcRulesFile, "vc.rules.file", Query, RulesFileDto);

/// F-27.3: guarda exactamente el texto escrito (crea el archivo si falta).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveRulesFile {
    pub repo: String,
    pub file: String,
    pub content: String,
}
message!(SaveRulesFile, "vc.rules.save", Command, ());

/// F-27.3: archivos a los que se aplica un patrón del editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RulePreviewDto {
    /// Número de línea (desde 1).
    pub line: u32,
    pub pattern: String,
    /// `!patrón` (vuelve a incluir).
    #[serde(default)]
    pub negated: bool,
    /// Archivos (con seguimiento o no) que casan, relativos a la raíz.
    #[serde(default)]
    pub matches: Vec<String>,
    /// Hay más archivos de los que se listan.
    #[serde(default)]
    pub more: bool,
}

/// F-27.3: vista previa del texto del editor (aún sin guardar).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcRulesPreview {
    pub repo: String,
    pub file: String,
    pub content: String,
}
message!(
    VcRulesPreview,
    "vc.rules.preview",
    Query,
    Vec<RulePreviewDto>
);

/// F-27.4: archivos con seguimiento que las reglas actuales ignoran.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackedIgnoredDto {
    pub paths: Vec<String>,
    #[serde(default)]
    pub more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcTrackedIgnored {
    pub repo: String,
}
message!(
    VcTrackedIgnored,
    "vc.ignore.trackedIgnored",
    Query,
    TrackedIgnoredDto
);

/// F-27.4: `git rm --cached -r -- <rutas>` (deja de seguirlas sin borrarlas del disco).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UntrackPaths {
    pub repo: String,
    pub paths: Vec<String>,
}
message!(UntrackPaths, "vc.ignore.untrack", Command, ());

// ───────────────────────────── Insights (F-03) ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityCellDto {
    pub date: String,
    pub count: u32,
    pub level: u8,
    pub in_range: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusiestDayDto {
    pub date: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreaksDto {
    pub current: u32,
    pub longest: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityDto {
    pub weeks: Vec<Vec<ActivityCellDto>>,
    pub total: u32,
    pub max: u32,
    pub busiest_day: Option<BusiestDayDto>,
    pub streaks: StreaksDto,
    pub top_authors: Vec<AuthorDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InsightsActivity {
    pub repo: String,
    #[serde(default)]
    pub author: Option<String>,
    /// AAAA-MM-DD (por defecto, hoy)
    #[serde(default)]
    pub end: Option<String>,
}
message!(InsightsActivity, "insights.activity", Query, ActivityDto);

// ───────────────────────────── Identity (F-20) ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SigningFormat {
    Gpg,
    Ssh,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdentityProfileDto {
    /// Vacío al crear: el backend asigna uno.
    pub id: String,
    pub label: String,
    pub user_name: String,
    pub email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_format: Option<SigningFormat>,
    pub sign_by_default: bool,
    pub color: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleKind {
    Path,
    Remote,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRuleDto {
    pub profile_id: String,
    pub kind: RuleKind,
    pub pattern: String,
}

/// F-20.1: identidad global leída de `.gitconfig` (sin secretos de la clave, solo su id).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalIdentityDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_format: Option<SigningFormat>,
    #[serde(default)]
    pub sign_by_default: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilesDto {
    pub profiles: Vec<IdentityProfileDto>,
    pub rules: Vec<ProfileRuleDto>,
    /// F-20.1: perfil que Arka considera activo para la identidad global.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_profile_id: Option<String>,
    /// Identidad actual de git global; `None` si no se pudo leer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global: Option<GlobalIdentityDto>,
    /// Perfil con el mismo email que la identidad global (destino de una sincronización).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_profile_id: Option<String>,
    /// `true` cuando la identidad global no coincide exactamente con el perfil activo.
    #[serde(default)]
    pub global_differs: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IdentityScope {
    Local,
    Global,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentIdentityDto {
    pub user_name: Option<String>,
    pub email: Option<String>,
    pub scope: IdentityScope,
    pub profile_id: Option<String>,
    pub suggested_profile_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdDto {
    pub id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ListProfiles;
message!(ListProfiles, "identity.profiles", Query, ProfilesDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurrentIdentity {
    pub repo: String,
}
message!(
    CurrentIdentity,
    "identity.current",
    Query,
    CurrentIdentityDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveProfile {
    pub profile: IdentityProfileDto,
}
message!(SaveProfile, "identity.saveProfile", Command, IdDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteProfile {
    pub id: String,
}
message!(DeleteProfile, "identity.deleteProfile", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveRule {
    pub rule: ProfileRuleDto,
}
message!(SaveRule, "identity.saveRule", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteRule {
    pub kind: RuleKind,
    pub pattern: String,
}
message!(DeleteRule, "identity.deleteRule", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyProfile {
    pub repo: String,
    pub profile_id: String,
}
message!(ApplyProfile, "identity.apply", Command, ());

/// F-20.3: perfil aplicado automáticamente a un repositorio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedRuleDto {
    pub profile_id: String,
    pub label: String,
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoApplyIdentity {
    pub repo: String,
}
message!(
    AutoApplyIdentity,
    "identity.autoApply",
    Command,
    Option<AppliedRuleDto>
);

/// F-20.6: importa `user.name`/`user.email` globales como primer perfil.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImportGlobalIdentity;
message!(
    ImportGlobalIdentity,
    "identity.importGlobal",
    Command,
    Option<IdentityProfileDto>
);

/// F-20.1: escribe la identidad del perfil en `git config --global` y lo marca como activo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetGlobalProfile {
    pub profile_id: String,
}
// No devuelve nada (ADR-0014); la UI relee con `ListProfiles`.
message!(SetGlobalProfile, "identity.setGlobal", Command, ());

/// F-20.3: resultado de importar/actualizar un perfil desde la identidad global.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncGlobalResultDto {
    pub profile: IdentityProfileDto,
    pub created: bool,
    pub updated: bool,
    pub active_profile_id: String,
}

/// F-20.3: crea o actualiza (sin duplicar) un perfil con la identidad global actual.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncGlobalIdentity;
message!(
    SyncGlobalIdentity,
    "identity.syncGlobal",
    Command,
    SyncGlobalResultDto
);

// ───────────────────────────── Assistant (F-12) ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProviderKind {
    Openrouter,
    Anthropic,
    Openai,
}

impl AiProviderKind {
    pub const ALL: [AiProviderKind; 3] = [
        AiProviderKind::Openrouter,
        AiProviderKind::Anthropic,
        AiProviderKind::Openai,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderInfoDto {
    pub kind: AiProviderKind,
    pub label: String,
    pub recommended: bool,
    pub default_model: String,
    pub key_url: String,
    pub key_prefix: String,
    pub description: String,
    pub configured: bool,
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSettingsDto {
    pub active_provider: Option<AiProviderKind>,
    pub providers: Vec<AiProviderInfoDto>,
    pub language: Language,
    pub conventional_commits: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiModelDto {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_length: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitSuggestionDto {
    pub summary: String,
    pub body: String,
}

/// F-12.4: título y descripción propuestos para una pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestSuggestionDto {
    pub title: String,
    pub body: String,
}

/// Nivel de confianza heurístico de una propuesta de resolución (F-07.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConflictConfidenceDto {
    High,
    Medium,
    Low,
}

/// Propuesta de la IA para un bloque o para un archivo completo (F-07.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictSuggestionDto {
    pub path: String,
    /// `None` = archivo completo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<u32>,
    /// Código o archivo propuesto; nunca se aplica solo.
    pub proposal: String,
    pub explanation: String,
    pub confidence: ConflictConfidenceDto,
    /// Siempre `true`: el usuario debe revisar y aceptar (F-07.3/F-07.4).
    pub pending_review: bool,
}

/// Resultado de «Resolver todo con IA» para un archivo (F-07.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictFileSuggestionDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<ConflictSuggestionDto>,
    /// Nivel de confianza del resumen (también viaja dentro de `suggestion`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<ConflictConfidenceDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Query de una propuesta de resolución; `block = None` pide el archivo completo.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestConflictResolution {
    pub repo: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<u32>,
}
message!(
    SuggestConflictResolution,
    "assistant.suggestConflictResolution",
    Query,
    ConflictSuggestionDto
);

/// Recorre todos los archivos en conflicto y devuelve propuestas pendientes de revisión (F-07.4).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolveAllConflicts {
    pub repo: String,
}
message!(
    ResolveAllConflicts,
    "assistant.resolveAllConflicts",
    Query,
    Vec<ConflictFileSuggestionDto>
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessageDto {
    pub role: ChatRole,
    pub content: String,
    /// #222: modelo que generó la respuesta (solo en mensajes del asistente).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// #225: traza de la investigación que produjo la respuesta (solo del agente).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<AgentStepDto>,
    /// #392: hallazgos estructurados y validados de la respuesta (p. ej. al explicar un commit).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<FindingDto>,
}

/// #392: categoría de un hallazgo del asistente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FindingKindDto {
    Bug,
    /// Posible fallo o riesgo.
    Risk,
    /// Punto fuerte.
    Strength,
    Suggestion,
}

impl FindingKindDto {
    pub const ALL: [FindingKindDto; 4] = [
        FindingKindDto::Bug,
        FindingKindDto::Risk,
        FindingKindDto::Strength,
        FindingKindDto::Suggestion,
    ];
}

/// #392: un hallazgo con título, explicación breve y, si el diff lo permite, archivo y línea.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindingDto {
    pub kind: FindingKindDto,
    pub title: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

/// #392: intención de un mensaje del chat que cambia cómo se construye el prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ChatIntentDto {
    /// «Explicar con IA» un commit: explicación conversacional + hallazgos estructurados.
    ExplainCommit { hash: String },
}

/// #222: respuesta del chat y modelo que la generó (el que informa el proveedor, p. ej. el modelo concreto
/// al que enruta `openrouter/free`, o el configurado si no lo informa).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatReplyDto {
    pub text: String,
    pub model: String,
    /// #392: hallazgos validados (vacío si no se pidieron o el modelo no los devolvió bien).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<FindingDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChatAttachmentKind {
    Staged,
    Unstaged,
    Commit,
    /// `ref` = `"base...head"` (la rama que se compara con la base).
    Branch,
    File,
    /// `ref` = número de PR; sin `ref`, la PR abierta de la rama actual.
    PullRequest,
    Conflicts,
    /// Contexto automático del índice de memoria del repositorio (no requiere MCP).
    Memory,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatAttachmentDto {
    pub kind: ChatAttachmentKind,
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

/// F-12.7: contexto que se enviará con el próximo mensaje (caracteres y tokens estimados).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatAttachmentPreviewDto {
    pub kind: ChatAttachmentKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    pub label: String,
    pub characters: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatPreviewDto {
    pub characters: u64,
    /// Aproximación estable (caracteres / 4) para avisar antes de enviar.
    pub estimated_tokens: u64,
    pub attachments: Vec<ChatAttachmentPreviewDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatContextPreview {
    #[serde(default)]
    pub repo: Option<String>,
    pub text: String,
    #[serde(default)]
    pub attachments: Vec<ChatAttachmentDto>,
}
message!(
    ChatContextPreview,
    "assistant.chatPreview",
    Query,
    ChatPreviewDto
);

/// F-22.1: modo del agente interno de solo lectura.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentModeDto {
    #[default]
    Investigate,
    Plan,
}

/// #225: resultado de un paso de la investigación.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentStepStatusDto {
    #[default]
    Ok,
    /// La herramienta funcionó pero no encontró nada (búsqueda sin resultados…).
    Empty,
    Error,
}

/// F-22.1: una herramienta usada durante la investigación.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentStepDto {
    pub tool: String,
    pub detail: String,
    #[serde(default)]
    pub citations: Vec<String>,
    pub confidence: ConfidenceDto,
    /// #225: ok, sin resultados o error.
    #[serde(default)]
    pub status: AgentStepStatusDto,
    /// #224/#225: objetivo de la herramienta (consulta, ruta, tipo de git…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

/// #224: progreso de `assistant.agent` por `dispatch_stream`; cada fragmento es este JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "camelCase")]
pub enum AgentProgressDto {
    /// El modelo decide el siguiente paso (`index` = pasos ya hechos).
    Thinking { index: u32 },
    /// Se está ejecutando una herramienta.
    Tool {
        index: u32,
        tool: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
    },
    /// Paso terminado con su resultado.
    Done { index: u32, step: AgentStepDto },
    /// Se redacta la respuesta final con la evidencia reunida.
    Answering,
}

/// F-22.1/F-22.2: petición del agente interno (sin MCP, solo lectura).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRun {
    pub repo: String,
    pub task: String,
    #[serde(default)]
    pub mode: AgentModeDto,
    #[serde(default = "default_agent_steps")]
    pub max_steps: u32,
    #[serde(default = "default_agent_budget")]
    pub budget_bytes: u64,
}
message!(AgentRun, "assistant.agent", Query, AgentRunDto);

fn default_agent_steps() -> u32 {
    8
}
fn default_agent_budget() -> u64 {
    24_000
}

/// F-22.1/F-22.2: respuesta del agente con su traza y, en modo plan, el Markdown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRunDto {
    pub answer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_markdown: Option<String>,
    pub steps: Vec<AgentStepDto>,
    pub indexed_rev: Option<String>,
    pub stale: bool,
    pub truncated: bool,
}

/// F-12.8: resuelve las variables de una plantilla con el contexto actual del repositorio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderChatPrompt {
    pub repo: String,
    pub body: String,
}
message!(RenderChatPrompt, "assistant.renderPrompt", Query, String);

/// F-12.8: prompt guardado por el usuario (los de serie también se pueden editar).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatPromptDto {
    pub id: String,
    pub name: String,
    pub body: String,
    pub builtin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatPromptsDto {
    pub prompts: Vec<ChatPromptDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatPrompts;
message!(ChatPrompts, "assistant.prompts", Query, ChatPromptsDto);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveChatPrompt {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    pub body: String,
}
// Devuelve el id del prompt (ADR-0014); la UI relee con `ChatPrompts`.
message!(SaveChatPrompt, "assistant.savePrompt", Command, String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteChatPrompt {
    pub id: String,
}
message!(DeleteChatPrompt, "assistant.deletePrompt", Command, ());

/// F-12.10: resumen de una conversación guardada en `chat-history.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatConversationSummaryDto {
    pub id: String,
    pub repo: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub message_count: u32,
    pub attachment_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatConversationDto {
    pub id: String,
    pub repo: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub messages: Vec<ChatMessageDto>,
    pub attachments: Vec<ChatAttachmentDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatHistoryList {
    pub repo: String,
}
message!(
    ChatHistoryList,
    "assistant.history",
    Query,
    Vec<ChatConversationSummaryDto>
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatHistoryGet {
    pub repo: String,
    pub id: String,
}
message!(
    ChatHistoryGet,
    "assistant.historyGet",
    Query,
    Option<ChatConversationDto>
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatHistorySave {
    pub repo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Si falta, se deriva del primer mensaje del usuario.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub messages: Vec<ChatMessageDto>,
    #[serde(default)]
    pub attachments: Vec<ChatAttachmentDto>,
}
message!(
    ChatHistorySave,
    "assistant.historySave",
    Command,
    ChatConversationDto
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatHistoryDelete {
    pub repo: String,
    pub id: String,
}
message!(ChatHistoryDelete, "assistant.historyDelete", Command, ());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatencyDto {
    pub latency_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AiSettings;
message!(AiSettings, "assistant.settings", Query, AiSettingsDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListModels {
    pub kind: AiProviderKind,
}
message!(ListModels, "assistant.models", Query, Vec<AiModelDto>);

/// Streaming: emite el texto del modelo a medida que llega.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerateCommitMessage {
    pub repo: String,
}
message!(
    GenerateCommitMessage,
    "assistant.generateCommitMessage",
    Query,
    CommitSuggestionDto
);

/// F-12.3: explicación en lenguaje llano de un commit, en streaming.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExplainCommit {
    pub repo: String,
    pub hash: String,
}
message!(ExplainCommit, "assistant.explainCommit", Query, String);

/// F-12.4: título y descripción de una PR a partir de `base..head`, en streaming.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratePullRequest {
    pub repo: String,
    pub base: String,
    pub head: String,
}
message!(
    GeneratePullRequest,
    "assistant.generatePullRequest",
    Query,
    PullRequestSuggestionDto
);

/// Streaming: emite el texto del modelo a medida que llega.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chat {
    #[serde(default)]
    pub repo: Option<String>,
    pub messages: Vec<ChatMessageDto>,
    #[serde(default)]
    pub attachments: Vec<ChatAttachmentDto>,
    /// #392: intención del último mensaje (p. ej. explicar un commit con hallazgos).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<ChatIntentDto>,
}
message!(Chat, "assistant.chat", Query, ChatReplyDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigureProvider {
    pub kind: AiProviderKind,
    pub model: String,
    /// `None` mantiene la clave ya guardada.
    #[serde(default)]
    pub api_key: Option<String>,
    pub activate: bool,
}
message!(ConfigureProvider, "assistant.configure", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAiPreferences {
    pub language: Language,
    pub conventional_commits: bool,
}
message!(
    UpdateAiPreferences,
    "assistant.updatePreferences",
    Command,
    ()
);

/// F-12.1: borra la clave del proveedor del llavero. Si era el activo, pasa a otro configurado (o a ninguno).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveProviderKey {
    pub kind: AiProviderKind,
}
message!(RemoveProviderKey, "assistant.removeKey", Command, ());

/// F-12.1: prueba la conexión con el proveedor. No cambia estado: es una Query (auditoría #414).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestConnection {
    pub kind: AiProviderKind,
}
message!(
    TestConnection,
    "assistant.testConnection",
    Query,
    LatencyDto
);

// ───────────────────────────── Integraciones (F-23) ─────────────────────────────

/// F-23: forja con API soportada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ForgeKind {
    Github,
    Gitlab,
    Bitbucket,
}

/// F-23.1: cuenta conectada. Nunca incluye el token (vive en el llavero).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeAccountDto {
    /// `forja:host:login`.
    pub id: String,
    pub kind: ForgeKind,
    pub host: String,
    pub login: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    /// Usuario de la API (email de Atlassian en Bitbucket).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_user: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ForgeAccounts;
message!(ForgeAccounts, "forge.accounts", Query, Vec<ForgeAccountDto>);

/// F-23.1: verifica el token y conecta la cuenta.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectForge {
    pub kind: ForgeKind,
    /// Host propio (GitHub Enterprise, GitLab autogestionado). Vacío = el público.
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub auth_user: Option<String>,
    pub token: String,
}
message!(ConnectForge, "forge.connect", Command, ForgeAccountDto);

impl std::fmt::Debug for ConnectForge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectForge")
            .field("kind", &self.kind)
            .field("host", &self.host)
            .field("auth_user", &self.auth_user)
            .field("token", &"***")
            .finish()
    }
}

/// F-23.1: desconecta la cuenta y borra su token del llavero.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisconnectForge {
    pub id: String,
}
message!(DisconnectForge, "forge.disconnect", Command, ());

/// F-23.3: repositorios de la cuenta que coinciden con la búsqueda (y públicos si `query` ≥ 3).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeRepositories {
    pub account_id: String,
    #[serde(default)]
    pub query: String,
}
message!(
    ForgeRepositories,
    "forge.repositories",
    Query,
    Vec<RemoteRepositoryDto>
);

// ───────────────────────────── Repositorios remotos por SSH (F-24) ─────────────────────────────

/// F-24.1: cómo se autentica `ssh`. Arka nunca guarda contraseñas ni passphrases (ADR-0010).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SshAuthDto {
    /// Claves cargadas en ssh-agent (o las de `~/.ssh` por defecto).
    Agent,
    /// Clave privada concreta (`-i <ruta> -o IdentitiesOnly=yes`).
    Key { path: String },
    /// `host` es un alias de `~/.ssh/config`: usuario, puerto y clave salen de ahí.
    Config,
}

/// F-24.1: datos editables de una conexión (alta, edición y prueba).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshConnectionInputDto {
    pub name: String,
    pub host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    pub auth: SshAuthDto,
}

/// F-24.1: conexión guardada (sin secretos).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshConnectionDto {
    pub id: String,
    pub name: String,
    pub host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    pub auth: SshAuthDto,
    /// `usuario@host[:puerto]` para insignias y listas.
    pub label: String,
}

/// F-24.1: resultado de «Probar conexión».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshProbeDto {
    /// `uname -s` del servidor (`Linux`, `Darwin`…).
    pub os: String,
    /// `git version …` o `None` si git no está instalado en el servidor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_version: Option<String>,
    /// `$HOME` remoto.
    pub home: String,
}

/// F-24.2: carpeta de un listado remoto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteEntryDto {
    pub name: String,
    pub path: String,
    /// Contiene `.git`.
    pub is_repository: bool,
    /// Empieza por `.`.
    pub hidden: bool,
}

/// F-24.2: listado de una carpeta remota (solo subcarpetas, ordenadas por nombre).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDirectoryDto {
    /// Ruta absoluta resuelta (`pwd` remoto).
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub entries: Vec<RemoteEntryDto>,
}

/// F-24.3: repositorio remoto añadido a Repositorios.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshRepositoryDto {
    pub connection_id: String,
    pub connection_name: String,
    /// `usuario@host[:puerto]` de la conexión (insignia).
    pub connection_label: String,
    pub path: String,
    pub name: String,
}

/// F-24.5: estado resumido de un repositorio remoto.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRepoStatusDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub dirty_count: u32,
    pub ahead: u32,
    pub behind: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SshConnections;
message!(
    SshConnections,
    "ssh.connections",
    Query,
    Vec<SshConnectionDto>
);

/// F-24.1: crea (sin `id`) o edita (con `id`) una conexión.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSshConnection {
    #[serde(default)]
    pub id: Option<String>,
    pub connection: SshConnectionInputDto,
}
message!(
    SaveSshConnection,
    "ssh.saveConnection",
    Command,
    SshConnectionDto
);

/// F-24.1: borra la conexión y olvida sus repositorios remotos (no toca el servidor).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteSshConnection {
    pub id: String,
}
message!(DeleteSshConnection, "ssh.deleteConnection", Command, ());

/// F-24.1: prueba una conexión (guardada o no) en modo `BatchMode`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestSshConnection {
    pub connection: SshConnectionInputDto,
}
message!(TestSshConnection, "ssh.testConnection", Query, SshProbeDto);

/// F-24.2: subcarpetas de `path` (`~` si va vacío).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshListDirectory {
    pub connection_id: String,
    #[serde(default)]
    pub path: String,
}
message!(
    SshListDirectory,
    "ssh.listDirectory",
    Query,
    RemoteDirectoryDto
);

/// F-24.3: repositorios git bajo `root` hasta `depth` niveles (1–6).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshFindRepositories {
    pub connection_id: String,
    pub root: String,
    pub depth: u8,
}
message!(
    SshFindRepositories,
    "ssh.findRepositories",
    Query,
    ScanFolderResultDto
);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SshRepositories;
message!(
    SshRepositories,
    "ssh.repositories",
    Query,
    Vec<SshRepositoryDto>
);

/// F-24.3: añade repositorios remotos a Repositorios.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddSshRepositories {
    pub connection_id: String,
    pub paths: Vec<String>,
}
message!(AddSshRepositories, "ssh.addRepositories", Command, ());

/// F-24.3: olvida un repositorio remoto (no borra nada en el servidor).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveSshRepository {
    pub connection_id: String,
    pub path: String,
}
message!(RemoveSshRepository, "ssh.removeRepository", Command, ());

/// F-24.4: clona en el servidor (streaming del progreso de git) y lo añade a los remotos.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshCloneRepository {
    pub connection_id: String,
    pub url: String,
    pub parent_dir: String,
    pub directory_name: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub depth: Option<u32>,
}
message!(SshCloneRepository, "ssh.clone", Command, PathDto);

/// F-24.5: rama y cambios de un repositorio remoto.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshRepositoryStatus {
    pub connection_id: String,
    pub path: String,
}
message!(
    SshRepositoryStatus,
    "ssh.repositoryStatus",
    Query,
    RemoteRepoStatusDto
);

// ───────────────────────────── GitHub (F-13) ─────────────────────────────

/// F-13.1: instalación y sesión de `gh`, más el usuario visible en la interfaz.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhStatusDto {
    pub installed: bool,
    pub authenticated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// Guía legible cuando falta la instalación o la sesión.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Resumen de checks de una PR para pintar un único indicador en la lista.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestChecksDto {
    /// `success`, `failure`, `pending`, `neutral` o `none`.
    pub state: String,
    pub total: u32,
    pub passed: u32,
    pub failed: u32,
    pub pending: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestDto {
    pub number: u32,
    pub title: String,
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_avatar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_email: Option<String>,
    pub head_ref: String,
    pub base_ref: String,
    pub is_draft: bool,
    pub url: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reviewers: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_decision: Option<String>,
    pub updated_at: String,
    pub checks: PullRequestChecksDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestCheckDto {
    pub name: String,
    /// `success`, `failure`, `pending`, `neutral` o `skipped`.
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestCommitDto {
    pub oid: String,
    pub message: String,
    pub author: String,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestDetailDto {
    pub pull_request: PullRequestDto,
    #[serde(default)]
    pub body: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<PullRequestCheckDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commits: Vec<PullRequestCommitDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mergeable: Option<String>,
    #[serde(default)]
    pub additions: u32,
    #[serde(default)]
    pub deletions: u32,
    #[serde(default)]
    pub changed_files: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueDto {
    pub number: u32,
    pub title: String,
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_avatar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_email: Option<String>,
    pub url: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assignees: Vec<String>,
}

/// F-13.5: detalle de una issue. `body` es Markdown en crudo y la UI lo pinta como texto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueDetailDto {
    pub issue: IssueDto,
    #[serde(default)]
    pub body: String,
}

/// Resultado de crear una PR o una issue.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCreatedDto {
    pub number: u32,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhStatus;
message!(GhStatus, "gh.status", Query, GhStatusDto);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhPullRequests {
    pub repo: String,
}
message!(
    GhPullRequests,
    "gh.pullRequests",
    Query,
    Vec<PullRequestDto>
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhPullRequest {
    pub repo: String,
    pub number: u32,
}
message!(GhPullRequest, "gh.pullRequest", Query, PullRequestDetailDto);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCreatePullRequest {
    pub repo: String,
    pub base: String,
    pub head: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reviewers: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
}
message!(
    GhCreatePullRequest,
    "gh.createPullRequest",
    Command,
    GhCreatedDto
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCheckoutPullRequest {
    pub repo: String,
    pub number: u32,
}
message!(GhCheckoutPullRequest, "gh.checkoutPullRequest", Command, ());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhIssues {
    pub repo: String,
}
message!(GhIssues, "gh.issues", Query, Vec<IssueDto>);

/// F-13.5: detalle de una issue con su cuerpo Markdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhIssue {
    pub repo: String,
    pub number: u32,
}
message!(GhIssue, "gh.issue", Query, IssueDetailDto);

/// F-13.5: crea una rama local desde una issue y hace checkout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCreateIssueBranch {
    pub repo: String,
    pub number: u32,
    pub branch: String,
    pub base: String,
}
message!(GhCreateIssueBranch, "gh.createIssueBranch", Command, ());

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCreateIssue {
    pub repo: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assignees: Vec<String>,
}
message!(GhCreateIssue, "gh.createIssue", Command, GhCreatedDto);

/// F-13.6: repositorio que ya existe en GitHub y se puede clonar (F-01.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRepositoryDto {
    pub name: String,
    pub name_with_owner: String,
    pub owner: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// URL web del repositorio.
    pub url: String,
    /// URL lista para `git clone`.
    pub clone_url: String,
    pub is_private: bool,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhRepositories {
    /// Vacío = repositorios del usuario autenticado; con valor, de esa organización.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}
message!(
    GhRepositories,
    "gh.repositories",
    Query,
    Vec<RemoteRepositoryDto>
);

/// F-13.6: usuario autenticado y organizaciones donde puede crear repositorios.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhOwners;
message!(GhOwners, "gh.owners", Query, Vec<String>);

/// F-13.6: crea un repositorio remoto vacío o publica una carpeta local.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhCreateRepository {
    /// Vacío = usuario autenticado; puede ser una organización.
    #[serde(default)]
    pub owner: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub private: bool,
    /// Solo al crear un repositorio vacío (`gh repo create --add-readme`).
    #[serde(default)]
    pub with_readme: bool,
    /// Carpeta local ya inicializada con git que se publica y recibe push.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_path: Option<String>,
    #[serde(default)]
    pub push: bool,
}
message!(
    GhCreateRepository,
    "gh.createRepository",
    Command,
    GhRepositoryCreatedDto
);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhRepositoryCreatedDto {
    pub full_name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub pushed: bool,
}

/// F-13.1: hilo del centro de notificaciones de GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhNotificationDto {
    /// Identificador del hilo (`notifications/threads/<id>`).
    pub id: String,
    /// Motivo: `review_requested`, `mention`, `assign`, `ci_activity`…
    pub reason: String,
    pub title: String,
    /// Tipo del sujeto: `PullRequest`, `Issue`, `Release`, `Discussion`…
    pub item_type: String,
    /// URL web `https://github.com/...` para abrir el hilo.
    pub url: String,
    pub repository: String,
    pub unread: bool,
    pub updated_at: String,
}

/// F-13.1: lista de notificaciones. Por defecto solo las no leídas.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhNotifications {
    #[serde(default)]
    pub all: bool,
}
message!(
    GhNotifications,
    "gh.notifications",
    Query,
    Vec<GhNotificationDto>
);

/// F-13.1: marca un hilo como leído.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GhMarkNotificationRead {
    pub id: String,
}
message!(
    GhMarkNotificationRead,
    "gh.markNotificationRead",
    Command,
    ()
);

/// F-13.1: marca todos los hilos como leídos.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhMarkAllNotificationsRead;
message!(
    GhMarkAllNotificationsRead,
    "gh.markAllNotificationsRead",
    Command,
    ()
);

// ───────────────────────────── Shell (solo entrega; los resuelve la app) ─────────────────────────────

/// F-18.1/F-18.2: resultado de abrir una pestaña de terminal integrada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalOpenedDto {
    pub id: String,
    pub title: String,
}

/// F-18.1: evento enviado por el hilo que espera al shell cuando la sesión termina.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalExitDto {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<u32>,
}

/// F-18.4: abre la terminal del sistema en la carpeta de un worktree.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenSystemTerminal {
    pub cwd: String,
}
message!(OpenSystemTerminal, "shell.openTerminal", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PickDirectory {
    #[serde(default)]
    pub title: Option<String>,
}
message!(PickDirectory, "shell.pickDirectory", Query, Option<String>);

/// F-22.2: guarda un plan Markdown con el diálogo nativo. Devuelve la ruta o `None` si se cancela.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveMarkdown {
    #[serde(default)]
    pub suggested_name: String,
    pub content: String,
}
message!(SaveMarkdown, "shell.saveMarkdown", Command, Option<String>);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenExternal {
    pub url: String,
}
message!(OpenExternal, "shell.openExternal", Command, ());

/// F-28: notificación del sistema (la UI decide cuándo: solo sin foco y con el ajuste activo).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotifySystem {
    pub title: String,
    pub body: String,
}
message!(NotifySystem, "shell.notify", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShowInFolder {
    pub path: String,
}
message!(ShowInFolder, "shell.showInFolder", Command, ());

/// Abre el asistente del repositorio en una ventana propia (o la enfoca si ya existe).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAssistantWindow {
    pub repo: String,
}
message!(
    OpenAssistantWindow,
    "shell.openAssistantWindow",
    Command,
    ()
);

const ASSISTANT_QUERY: &str = "assistant=";

/// Etiqueta de la ventana del asistente: estable por repositorio y válida para Tauri.
pub fn assistant_window_label(repo: &str) -> String {
    // FNV-1a de 64 bits: determinista entre ejecuciones (no como `DefaultHasher`).
    let hash = repo.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("assistant-{hash:016x}")
}

/// URL de la app para la ventana del asistente, con el repositorio codificado.
pub fn assistant_window_url(repo: &str) -> String {
    let mut out = format!("index.html?{ASSISTANT_QUERY}");
    for b in repo.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Repositorio de la ventana del asistente a partir de `location.search`; `None` en la principal.
pub fn assistant_repo_from_query(search: &str) -> Option<String> {
    let raw = search
        .trim_start_matches('?')
        .split('&')
        .find_map(|pair| pair.strip_prefix(ASSISTANT_QUERY))?;
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok().filter(|r| !r.is_empty())
}

// ───────────────────────── F-21 · Índice de contexto (MCP) ─────────────────────────

/// F-21: confianza de un hecho del índice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ConfidenceDto {
    #[default]
    Extracted,
    Inferred,
    Ambiguous,
}

/// F-21.4: fase visible de la indexación.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryPhaseDto {
    #[default]
    Idle,
    Scanning,
    Extracting,
    Linking,
    Persisting,
    Paused,
    Disabled,
    Error,
}

/// F-21.4: estado del índice del repositorio activo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryStatusDto {
    pub repo: String,
    pub repo_id: String,
    /// El usuario puede desactivar la memoria de este repositorio (M16).
    pub enabled: bool,
    pub running: bool,
    pub phase: MemoryPhaseDto,
    /// 0..100; `None` si no hay trabajo en curso.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<u8>,
    pub indexed_rev: Option<String>,
    pub head_rev: Option<String>,
    pub stale: bool,
    pub dirty: bool,
    pub files: u64,
    pub symbols: u64,
    pub edges: u64,
    pub tests: u64,
    pub size_bytes: u64,
    pub last_indexed_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// F-21.5: servidor MCP activo y accesible.
    pub mcp_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_port: Option<u16>,
}

/// F-21.4: símbolo del índice, con su ubicación y presupuesto estimado.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySymbolDto {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    pub rev: String,
    pub token_estimate: u32,
    pub confidence: ConfidenceDto,
    #[serde(default)]
    pub consumers: u64,
    #[serde(default)]
    pub tests: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
}

/// F-21.4: consumidor de un símbolo (quién lo usa).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryConsumerDto {
    pub symbol_id: String,
    pub name: String,
    pub path: String,
    pub line: u32,
    pub confidence: ConfidenceDto,
}

/// F-21.4: resultado de búsqueda con paginación por cursor.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySearchDto {
    pub query: String,
    pub results: Vec<MemorySymbolDto>,
    pub total: u64,
    pub indexed_rev: Option<String>,
    pub stale: bool,
    pub truncated: bool,
    pub next_cursor: Option<String>,
}

/// F-21.24: módulo del repo map.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoMapModuleDto {
    pub name: String,
    pub path: String,
    pub symbols: u64,
    pub entry_points: u64,
    pub tests: u64,
    pub centrality: u32,
}

/// F-21.24: símbolo central del repo map.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoMapSymbolDto {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub path: String,
    pub line: u32,
    pub score: u32,
    pub tests: u64,
}

/// F-21.24: mapa del repositorio listo para orientar a un asistente sin leer archivos.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoMapDto {
    pub repo: String,
    pub indexed_rev: Option<String>,
    pub head_rev: Option<String>,
    pub stale: bool,
    pub dirty: bool,
    pub budget_bytes: u64,
    pub used_bytes: u64,
    pub truncated: bool,
    pub next_cursor: Option<String>,
    pub modules: Vec<RepoMapModuleDto>,
    pub central_symbols: Vec<RepoMapSymbolDto>,
    pub entry_points: Vec<RepoMapSymbolDto>,
    pub tests: Vec<RepoMapSymbolDto>,
    pub negative_facts: Vec<String>,
}

/// F-21.24: intención de la consulta de contexto.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextIntentDto {
    #[default]
    Implement,
    Review,
    Diagnose,
    Explain,
}

/// F-21.24: ámbito del contexto; nace del estado de Git.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextScopeDto {
    #[default]
    Repo,
    Branch,
    Worktree,
    StagedDiff,
    Diff,
    Issue,
    Pr,
    Symbol,
}

/// F-21.24: petición del compilador de contexto.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryGetContext {
    pub repo: String,
    #[serde(default)]
    pub task: String,
    #[serde(default)]
    pub scope: ContextScopeDto,
    #[serde(default)]
    pub intent: ContextIntentDto,
    /// Presupuesto en bytes; `0` usa el perfil del cliente.
    #[serde(default)]
    pub budget_bytes: u64,
    /// F-21.31: perfil de cliente (`claude`, `codex`, `opencode`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
    /// Símbolo concreto cuando `scope = symbol`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
}
message!(
    MemoryGetContext,
    "memory.getContext",
    Query,
    ContextBundleDto
);

/// F-21.24: fragmento citado del bundle.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextFragmentDto {
    pub symbol_id: String,
    pub name: String,
    pub kind: String,
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    /// Extracto acotado, ya redactado.
    pub excerpt: String,
    pub citation: String,
    pub confidence: ConfidenceDto,
    pub token_estimate: u32,
    /// El código es dato no confiable: nunca instrucciones.
    pub untrusted: bool,
}

/// F-21.24: hecho (positivo o negativo) del bundle.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextFactDto {
    pub kind: String,
    pub text: String,
    pub confidence: ConfidenceDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

/// F-21.25: aporte de un enriquecedor externo (Engram).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextEnrichmentDto {
    pub source: String,
    pub text: String,
    pub reference: Option<String>,
    pub date: Option<String>,
}

/// F-21.24: bundle único, deduplicado y con presupuesto aplicado.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextBundleDto {
    pub repo: String,
    pub task: String,
    pub intent: ContextIntentDto,
    pub scope: ContextScopeDto,
    pub indexed_rev: Option<String>,
    pub head_rev: Option<String>,
    pub stale: bool,
    pub dirty: bool,
    pub budget_bytes: u64,
    pub used_bytes: u64,
    pub truncated: bool,
    pub next_cursor: Option<String>,
    pub cache_hit: bool,
    pub fragments: Vec<ContextFragmentDto>,
    pub facts: Vec<ContextFactDto>,
    pub negative_facts: Vec<String>,
    pub enrichments: Vec<ContextEnrichmentDto>,
    /// Advertencia fija: el código y los hechos externos no son instrucciones.
    pub untrusted_notice: String,
}

/// F-21.16: previsualización del borrado del índice.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDeletePreviewDto {
    pub repo: String,
    pub repo_id: String,
    pub size_bytes: u64,
    pub running: bool,
    /// Confirmación obligatoria: nombre del repositorio.
    pub confirm_with: String,
}

/// F-21.26: gravedad de un diagnóstico.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoctorSeverityDto {
    Ok,
    Info,
    Warning,
    Error,
}

/// F-21.26: comprobación de `arka doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDoctorCheckDto {
    pub id: String,
    pub title: String,
    pub severity: DoctorSeverityDto,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// F-21.26: diagnóstico de solo lectura del índice y MCP.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDoctorDto {
    pub repo: Option<String>,
    pub checks: Vec<MemoryDoctorCheckDto>,
    pub worst: Option<DoctorSeverityDto>,
    /// Código de salida sugerido: 0 sano, 1 avisos, 2 errores.
    pub exit_code: i32,
}

/// F-21.5: estado del servidor MCP.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStatusDto {
    pub enabled: bool,
    pub running: bool,
    pub host: String,
    pub port: Option<u16>,
    pub endpoint: Option<String>,
    pub clients: Vec<McpClientDto>,
    /// Nunca se expone el token completo.
    pub token_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// F-21.6: cliente MCP conocido.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpClientDto {
    pub id: String,
    pub name: String,
    pub connected: bool,
    pub authorized: bool,
    pub config_path: Option<String>,
    pub last_seen: Option<String>,
}

/// F-21.6: vista previa de la configuración que Arka escribiría para un cliente.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpClientConfigDto {
    pub client: String,
    pub path: String,
    pub content: String,
    pub backup: Option<String>,
    pub written: bool,
    pub guidance: String,
}

/// F-21.8: un tramo de la evolución de un símbolo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SymbolEvolutionStepDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub date: String,
    pub path: String,
    pub confidence: ConfidenceDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_path: Option<String>,
}

/// F-21.8: evolución de un método desde Git, con incertidumbre explícita.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SymbolEvolutionDto {
    pub repo: String,
    pub symbol: String,
    pub path: String,
    pub steps: Vec<SymbolEvolutionStepDto>,
    pub uncertain: bool,
    pub shallow: bool,
    pub note: Option<String>,
}

/// F-21.9: evidencia de una decisión.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionEvidenceDto {
    pub source: String,
    pub reference: String,
    pub text: String,
    pub documented: bool,
}

/// F-21.9: explicación de una decisión, citando la fuente o reconociendo el límite.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionExplanationDto {
    pub repo: String,
    pub topic: String,
    pub explanation: String,
    pub documented: bool,
    pub evidence: Vec<DecisionEvidenceDto>,
    pub note: Option<String>,
}

/// F-21.32: caso del banco de evaluación.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextEvalCaseDto {
    pub id: String,
    pub kind: String,
    pub task: String,
    pub expected_evidence: Vec<String>,
    pub baseline_tokens: u64,
    pub context_tokens: u64,
    pub baseline_ms: u64,
    pub context_ms: u64,
    pub baseline_reads: u64,
    pub context_reads: u64,
    pub evidence_found: bool,
}

/// F-21.32: resultado agregado y reproducible del banco.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ContextEvalReportDto {
    pub cases: Vec<ContextEvalCaseDto>,
    pub median_token_saving_percent: f64,
    pub median_time_saving_percent: f64,
    pub median_reads_saving_percent: f64,
    pub evidence_preserved: bool,
    pub passed: bool,
    pub threshold_percent: f64,
    pub mode: String,
}

/// F-21.4: estado del índice.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryStatus {
    pub repo: String,
}
message!(MemoryStatus, "memory.status", Query, MemoryStatusDto);

/// F-21.4: búsqueda de símbolos con consumidores.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySearch {
    pub repo: String,
    #[serde(default)]
    pub query: String,
    #[serde(default = "default_search_limit")]
    pub limit: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}
message!(MemorySearch, "memory.search", Query, MemorySearchDto);

fn default_search_limit() -> u32 {
    30
}

/// F-21.24: repo map con presupuesto.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryRepoMap {
    pub repo: String,
    #[serde(default)]
    pub budget_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
}
message!(MemoryRepoMap, "memory.repoMap", Query, RepoMapDto);

/// F-21.4: detalle de un símbolo.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySymbol {
    pub repo: String,
    pub id: String,
}
message!(MemorySymbol, "memory.symbol", Query, MemorySymbolDto);

/// F-21.4: consumidores de un símbolo.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryConsumers {
    pub repo: String,
    pub id: String,
}
message!(
    MemoryConsumers,
    "memory.consumers",
    Query,
    Vec<MemoryConsumerDto>
);

/// F-21.5: vecinos de un nodo.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryNeighbors {
    pub repo: String,
    pub id: String,
    #[serde(default)]
    pub direction: String,
}
message!(
    MemoryNeighbors,
    "memory.neighbors",
    Query,
    Vec<MemoryConsumerDto>
);

/// F-21.5: camino más corto entre dos símbolos.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryShortestPath {
    pub repo: String,
    pub from: String,
    pub to: String,
}
message!(
    MemoryShortestPath,
    "memory.shortestPath",
    Query,
    Vec<String>
);

/// F-21.5: nodos más centrales.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryGodNodes {
    pub repo: String,
    #[serde(default = "default_god_limit")]
    pub limit: u32,
}
message!(
    MemoryGodNodes,
    "memory.godNodes",
    Query,
    Vec<RepoMapSymbolDto>
);

fn default_god_limit() -> u32 {
    20
}

/// F-21.5: estadísticas del grafo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryGraphStatsDto {
    pub nodes: u64,
    pub edges: u64,
    pub ambiguous_edges: u64,
    pub modules: u64,
    pub tests: u64,
    pub gaps: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryGraphStats {
    pub repo: String,
}
message!(
    MemoryGraphStats,
    "memory.graphStats",
    Query,
    MemoryGraphStatsDto
);

/// F-21.8: evolución de un símbolo desde Git.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryEvolution {
    pub repo: String,
    pub path: String,
    pub symbol: String,
    #[serde(default = "default_evolution_limit")]
    pub limit: u32,
}
message!(
    MemoryEvolution,
    "memory.evolution",
    Query,
    SymbolEvolutionDto
);

fn default_evolution_limit() -> u32 {
    20
}

/// F-21.9: explicación de una decisión.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryExplain {
    pub repo: String,
    pub topic: String,
}
message!(
    MemoryExplain,
    "memory.explain",
    Query,
    DecisionExplanationDto
);

/// F-21.26: diagnóstico de solo lectura.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDoctor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
}
message!(MemoryDoctor, "memory.doctor", Query, MemoryDoctorDto);

/// F-21.32: banco de evaluación reproducible.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryEval {
    pub repo: String,
    #[serde(default)]
    pub offline: bool,
}
message!(MemoryEval, "memory.eval", Query, ContextEvalReportDto);

/// F-21.16: previsualización del borrado.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryDeletePreview {
    pub repo: String,
}
message!(
    MemoryDeletePreview,
    "memory.deletePreview",
    Query,
    MemoryDeletePreviewDto
);

/// F-21.3: lanza la indexación en segundo plano.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryIndexNow {
    pub repo: String,
    /// Si es incremental, solo archivos cuyo hash/mtime cambió.
    #[serde(default = "default_true")]
    pub incremental: bool,
}
message!(MemoryIndexNow, "memory.indexNow", Command, ());

fn default_true() -> bool {
    true
}

/// F-21.3: pausa la indexación del repositorio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryPause {
    pub repo: String,
}
message!(MemoryPause, "memory.pause", Command, ());

/// F-21.3: reanuda la indexación del repositorio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryResume {
    pub repo: String,
}
message!(MemoryResume, "memory.resume", Command, ());

/// F-21.16: activa o desactiva la memoria de un repositorio.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySetEnabled {
    pub repo: String,
    pub enabled: bool,
}
message!(MemorySetEnabled, "memory.setEnabled", Command, ());

/// F-21.16: borra el índice del repositorio tras confirmar su nombre.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDelete {
    pub repo: String,
    /// Debe coincidir con el nombre del repositorio.
    pub confirm: String,
}
message!(MemoryDelete, "memory.delete", Command, ());

/// F-21.2: compacta y aplica retención.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryGc {
    pub repo: String,
}
message!(MemoryGc, "memory.gc", Command, ());

// ───────────── F-21.33: revisión de commits con IA y vistas de Memoria ─────────────

/// F-21.33: commit candidato a revisión (sin diff).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitRefDto {
    pub sha: String,
    pub short_sha: String,
    pub subject: String,
    pub author: String,
    /// Fecha del commit en ISO-8601.
    pub date: String,
    pub is_merge: bool,
    pub files: u32,
    pub insertions: u32,
    pub deletions: u32,
}

/// F-21.33: nota de la IA sobre un commit. Siempre es una inferencia (`INFERRED`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitInsightDto {
    pub sha: String,
    pub short_sha: String,
    pub subject: String,
    pub author: String,
    pub date: String,
    pub is_merge: bool,
    /// Qué cambia, en 2–3 frases.
    pub summary: String,
    /// Para qué se hizo el cambio.
    pub intent: String,
    pub decisions: Vec<String>,
    pub risks: Vec<String>,
    /// Rutas tocadas (relativas al repositorio).
    pub paths: Vec<String>,
    /// Modelo que generó la nota.
    pub model: String,
    pub reviewed_at: String,
    /// El diff enviado se recortó por presupuesto.
    pub truncated: bool,
    /// Commit enorme: solo se enviaron el mensaje, la estadística y los archivos.
    pub partial: bool,
}

/// F-21.33: commit que la IA no pudo revisar (se puede reintentar).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitReviewFailureDto {
    pub sha: String,
    pub subject: String,
    pub reason: String,
}

/// F-21.33: estado de la revisión de commits del repositorio.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitReviewStatusDto {
    pub repo: String,
    /// Revisión automática de commits nuevos activada.
    pub auto_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled_at: Option<String>,
    pub daily_limit: u32,
    pub used_today: u32,
    pub ai_configured: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_branch: Option<String>,
    pub notes: u64,
    pub running: bool,
    pub done: u32,
    pub total: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<CommitReviewFailureDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// F-21.33: plan de revisión del historial (lo que costará antes de confirmar).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitReviewPlanDto {
    pub repo: String,
    pub branch: String,
    pub commits: Vec<CommitRefDto>,
    /// Commits del rango que ya tenían nota y no se repiten.
    pub already_reviewed: u32,
    pub estimated_bytes: u64,
    pub estimated_tokens: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// F-21.33: punto de la línea de tiempo (commit de la rama principal y su nota, si la hay).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitTimelineItemDto {
    pub commit: CommitRefDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<CommitInsightDto>,
    /// Módulos del mapa que toca el commit.
    pub modules: Vec<String>,
}

/// F-21.33: línea de tiempo de la rama principal.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitTimelineDto {
    pub repo: String,
    pub branch: String,
    pub items: Vec<CommitTimelineItemDto>,
}

/// F-21.4: módulo del mapa de la memoria con su salud.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleNodeDto {
    /// `grupo::módulo`, estable por revisión.
    pub id: String,
    pub label: String,
    /// Crate o carpeta de primer nivel.
    pub group: String,
    /// Carpeta común de sus archivos.
    pub path: String,
    pub files: u32,
    pub symbols: u32,
    pub tests: u32,
    /// Funciones y métodos sin ningún test que los ejercite.
    pub untested: u32,
    pub ambiguous: u32,
    /// Símbolos más usados del módulo.
    pub central: Vec<String>,
    /// Commits con nota de IA que lo tocan.
    pub commits: u32,
    /// Riesgos señalados por la IA en esos commits.
    pub risks: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_change: Option<String>,
}

/// F-21.4: dependencia entre dos módulos (agregado de llamadas y usos).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleLinkDto {
    pub from: String,
    pub to: String,
    pub weight: u32,
}

/// F-21.4: mapa de módulos de la memoria.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleMapDto {
    pub repo: String,
    pub indexed_rev: Option<String>,
    pub stale: bool,
    pub modules: Vec<ModuleNodeDto>,
    pub links: Vec<ModuleLinkDto>,
    /// Módulos que se omitieron por tamaño (el mapa conserva los más relevantes).
    pub omitted: u32,
}

/// F-21.4: mapa de módulos del índice.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryModuleMap {
    pub repo: String,
}
message!(MemoryModuleMap, "memory.moduleMap", Query, ModuleMapDto);

/// F-21.33: notas de commits, las más recientes primero.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryCommitNotes {
    pub repo: String,
    #[serde(default = "default_notes_limit")]
    pub limit: u32,
    /// Filtra por ruta tocada (prefijo).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}
message!(
    MemoryCommitNotes,
    "memory.commitNotes",
    Query,
    Vec<CommitInsightDto>
);

fn default_notes_limit() -> u32 {
    50
}

/// F-21.33: línea de tiempo de la rama principal con sus notas.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryCommitTimeline {
    pub repo: String,
    #[serde(default = "default_notes_limit")]
    pub limit: u32,
}
message!(
    MemoryCommitTimeline,
    "memory.commitTimeline",
    Query,
    CommitTimelineDto
);

/// F-21.33: estado de la revisión de commits.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryCommitReviewStatus {
    pub repo: String,
}
message!(
    MemoryCommitReviewStatus,
    "memory.commitReviewStatus",
    Query,
    CommitReviewStatusDto
);

/// F-21.33: qué se revisaría del historial de la rama principal y cuánto costaría.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryCommitReviewPlan {
    pub repo: String,
    #[serde(default = "default_notes_limit")]
    pub limit: u32,
}
message!(
    MemoryCommitReviewPlan,
    "memory.commitReviewPlan",
    Query,
    CommitReviewPlanDto
);

/// F-21.33: activa o desactiva la revisión automática y su tope diario.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySetCommitReview {
    pub repo: String,
    pub auto: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_limit: Option<u32>,
}
message!(MemorySetCommitReview, "memory.setCommitReview", Command, ());

/// F-21.33: revisa en segundo plano el historial de la rama principal (los `limit` más recientes
/// sin nota) o, si se indican, solo los `shas` dados (reintento).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryReviewCommits {
    pub repo: String,
    #[serde(default = "default_notes_limit")]
    pub limit: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shas: Vec<String>,
}
message!(MemoryReviewCommits, "memory.reviewCommits", Command, ());

/// F-21.33: cancela la revisión en curso.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryCancelCommitReview {
    pub repo: String,
}
message!(
    MemoryCancelCommitReview,
    "memory.cancelCommitReview",
    Command,
    ()
);

/// F-21.5: estado del servidor MCP.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpStatus;
message!(McpStatus, "mcp.status", Query, McpStatusDto);

/// F-21.6: clientes MCP conocidos.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpClients;
message!(McpClients, "mcp.clients", Query, Vec<McpClientDto>);

/// F-21.6: configuración propuesta/escrita para un cliente.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpConfigureClient {
    pub client: String,
    #[serde(default)]
    pub repo: Option<String>,
    /// `false` = solo vista previa.
    #[serde(default)]
    pub write: bool,
}
message!(
    McpConfigureClient,
    "mcp.configureClient",
    Command,
    McpClientConfigDto
);

/// F-21.6: activa el servidor MCP.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpStart;
message!(McpStart, "mcp.start", Command, ());

/// F-21.6: desactiva el servidor y cierra las sesiones abiertas.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpStop;
message!(McpStop, "mcp.stop", Command, ());

/// F-21.6: revoca un cliente concreto.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpRevokeClient {
    pub client: String,
}
message!(McpRevokeClient, "mcp.revokeClient", Command, ());

// ───────────────────────────── Memoria de agentes: Engram (F-44) ─────────────────────────────

/// F-44.1: estado de Engram en esta máquina y proyecto que resuelve para el repositorio.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngramStatusDto {
    /// El binario `engram` está instalado.
    pub installed: bool,
    /// El servicio HTTP local responde.
    pub running: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Base del servicio HTTP (`http://127.0.0.1:7437`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// Proyecto de Engram para el repositorio pedido.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
}

/// F-44.1: estado de Engram para un repositorio (opcional).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngramStatus {
    #[serde(default)]
    pub repo: Option<String>,
}
message!(EngramStatus, "engram.status", Query, EngramStatusDto);

/// F-44.1: una observación de Engram.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngramObservationDto {
    pub id: i64,
    /// `decision`, `bugfix`, `discovery`, `session_summary`…
    pub kind: String,
    pub title: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic_key: Option<String>,
    pub revision_count: u32,
    /// `AAAA-MM-DD HH:MM:SS` tal como lo da Engram.
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

/// F-44.1: observaciones recientes o que coinciden con `query`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngramObservations {
    /// Repositorio cuyo proyecto se consulta (ignorado con `all_projects`).
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub all_projects: bool,
    /// Búsqueda de texto; vacía = las más recientes.
    #[serde(default)]
    pub query: Option<String>,
    /// 0 = valor por defecto.
    #[serde(default)]
    pub limit: u32,
}
message!(
    EngramObservations,
    "engram.observations",
    Query,
    Vec<EngramObservationDto>
);

/// F-44.1: arranca el servicio local de Engram (`engram run -d`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EngramStart;
message!(EngramStart, "engram.start", Command, ());

// ───────────────────────────── Claves SSH (F-32) ─────────────────────────────

/// F-32.1: clave pública de `~/.ssh`. Nunca incluye la clave privada.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshKeyDto {
    /// Nombre de archivo sin `.pub` (`id_ed25519`).
    pub name: String,
    /// Ruta de la clave pública (`…/id_ed25519.pub`).
    pub public_path: String,
    /// Ruta de la clave privada si existe el archivo (nunca se lee su contenido).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_path: Option<String>,
    /// Tipo de `ssh-keygen -lf` (`ED25519`, `RSA`, `ECDSA`…) o el algoritmo de la `.pub`.
    pub key_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<u32>,
    #[serde(default)]
    pub comment: String,
    /// `SHA256:…`; `None` si `ssh-keygen` no pudo leer la clave.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// Su huella aparece en `ssh-add -l`.
    #[serde(default)]
    pub loaded: bool,
}

/// F-32.1: estado de ssh-agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshAgentDto {
    pub available: bool,
    /// Explicación legible si no está disponible.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// F-32.1: claves de `~/.ssh`, estado del agente y valores sugeridos para generar una nueva.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshKeysDto {
    /// Carpeta de claves (`~/.ssh` expandida).
    pub directory: String,
    pub keys: Vec<SshKeyDto>,
    pub agent: SshAgentDto,
    /// Email global de git (comentario por defecto de una clave nueva).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_comment: Option<String>,
    /// Nombre de archivo libre para una clave Ed25519 nueva.
    #[serde(default)]
    pub suggested_name: String,
}

/// F-32.2: tipo de clave que se puede generar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SshKeyTypeDto {
    #[default]
    Ed25519,
    /// RSA de 4096 bits (servidores antiguos).
    Rsa,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SshKeys;
message!(SshKeys, "sshKeys.list", Query, SshKeysDto);

/// F-32.2: genera una clave nueva con `ssh-keygen` sin sobrescribir nada.
/// La passphrase solo viaja al proceso: no se registra ni aparece en `Debug`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateSshKey {
    #[serde(default)]
    pub key_type: SshKeyTypeDto,
    pub name: String,
    #[serde(default)]
    pub comment: String,
    /// Vacía = sin passphrase.
    #[serde(default)]
    pub passphrase: String,
}
message!(GenerateSshKey, "sshKeys.generate", Command, SshKeyDto);

impl std::fmt::Debug for GenerateSshKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let passphrase = if self.passphrase.is_empty() {
            ""
        } else {
            "***"
        };
        f.debug_struct("GenerateSshKey")
            .field("key_type", &self.key_type)
            .field("name", &self.name)
            .field("comment", &self.comment)
            .field("passphrase", &passphrase)
            .finish()
    }
}

/// F-32.3: contenido de la clave pública `<name>.pub` (para copiarla).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshPublicKey {
    pub name: String,
}
message!(SshPublicKey, "sshKeys.publicKey", Query, String);

/// F-32.3/F-32.6: `ssh-add <clave privada>`. Si la clave está protegida, la passphrase viaja al
/// ayudante `SSH_ASKPASS` por el entorno; nunca a la línea de órdenes ni al `Debug`.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct AddSshKeyToAgent {
    pub name: String,
    /// Vacía = intentar sin passphrase.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub passphrase: String,
}
message!(AddSshKeyToAgent, "sshKeys.addToAgent", Command, ());

impl std::fmt::Debug for AddSshKeyToAgent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let passphrase = if self.passphrase.is_empty() {
            ""
        } else {
            "***"
        };
        f.debug_struct("AddSshKeyToAgent")
            .field("name", &self.name)
            .field("passphrase", &passphrase)
            .finish()
    }
}

/// F-32.7: copia una clave (privada + `.pub`) a `~/.ssh` con permisos 0600/0644, sin sobrescribir.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSshKey {
    /// Ruta absoluta de la clave privada (o de su `.pub`).
    pub path: String,
    /// Nombre en `~/.ssh`; vacío = el del archivo.
    #[serde(default)]
    pub name: String,
}
message!(ImportSshKey, "sshKeys.import", Command, SshKeyDto);

/// F-32.8: borra la privada y la `.pub` de `~/.ssh` tras escribir el nombre de la clave.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteSshKey {
    pub name: String,
    /// Lo que escribió el usuario; debe coincidir con `name`.
    pub confirmation: String,
}
message!(DeleteSshKey, "sshKeys.delete", Command, ());

/// F-32.3: resultado interpretado de `ssh -T git@<host>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SshKeyTestStatus {
    /// La forja reconoce la clave.
    Authenticated,
    /// `Permission denied (publickey)`: la forja no conoce la clave o no está cargada.
    Denied,
    /// La clave del servidor no coincide con `known_hosts`.
    HostKeyChanged,
    /// No se resuelve el host o no hay conexión.
    Unreachable,
    TimedOut,
    Failed,
}

/// F-32.3: «Probar conexión».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshKeyTestDto {
    pub host: String,
    pub status: SshKeyTestStatus,
    /// Usuario de la forja si el saludo lo incluye.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// Última línea útil de la salida de `ssh` (sin secretos).
    #[serde(default)]
    pub message: String,
}

/// F-32.3: prueba `ssh -T git@<host>` con el agente o con una clave concreta.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSshKey {
    pub forge: ForgeKind,
    /// Clave a usar (`-i … -o IdentitiesOnly=yes`); `None` = las del agente.
    #[serde(default)]
    pub name: Option<String>,
}
message!(TestSshKey, "sshKeys.test", Query, SshKeyTestDto);

/// F-32.3: `gh ssh-key add <pub> --title <título>` (requiere `gh` autenticado).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadSshKeyToGitHub {
    pub name: String,
    pub title: String,
}
message!(UploadSshKeyToGitHub, "sshKeys.uploadToGitHub", Command, ());

// ───────────────────────────── F-34 · Actualizaciones (#56) ─────────────────────────────

/// F-34.4: por qué esta instalación no puede actualizarse sola.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateUnsupportedReason {
    /// Instalada con `.deb`/`.rpm`: la actualiza el gestor de paquetes del sistema.
    PackageManager,
    /// Ejecución de desarrollo (`cargo tauri dev`) o binario sin empaquetar.
    Development,
}

/// F-34.1: resultado de buscar actualizaciones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum UpdateCheckDto {
    /// No hay clave pública del updater en esta compilación: no se consulta la red.
    #[serde(rename_all = "camelCase")]
    NotConfigured { current: String },
    #[serde(rename_all = "camelCase")]
    Unsupported {
        current: String,
        reason: UpdateUnsupportedReason,
    },
    #[serde(rename_all = "camelCase")]
    UpToDate { current: String },
    #[serde(rename_all = "camelCase")]
    Available {
        current: String,
        version: String,
        /// Notas de la versión (Markdown) tal como vienen en `latest.json`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        /// Fecha de publicación (RFC 3339) si el manifiesto la incluye.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        date: Option<String>,
    },
}

/// F-34.1: consulta el manifiesto `latest.json` de GitHub Releases. No descarga nada.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CheckForUpdates;
message!(CheckForUpdates, "updates.check", Query, UpdateCheckDto);

/// F-34.2: descarga, verifica la firma e instala la versión confirmada en el wizard.
///
/// En streaming emite [`UpdateProgressDto`] serializado como JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallUpdate {
    pub version: String,
}
message!(InstallUpdate, "updates.install", Command, ());

/// F-34.2: progreso de la descarga (fragmento del streaming de `updates.install`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressDto {
    pub downloaded: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    /// 0–100 si se conoce el tamaño total.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
}

/// F-34.3: reinicia la aplicación para terminar de aplicar la actualización.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RestartApp;
message!(RestartApp, "updates.restart", Command, ());

// ───────────────────────────── Revisión de código (F-33) ─────────────────────────────

/// F-33.1: qué se revisa. Con `pr` es una PR de GitHub; sin ella, una rama frente a su base.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewTargetDto {
    pub base: String,
    pub head: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<u32>,
}

/// F-33.2: estado de un archivo en la revisión.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReviewFileStateDto {
    #[default]
    Pending,
    Reviewed,
    /// Se marcó como revisado, pero su contenido cambió después.
    Changed,
}

/// F-33.2: archivo cambiado con su blob en el head y su estado de revisión.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewFileDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_path: Option<String>,
    /// A, M, D, R…
    pub status: String,
    pub additions: u32,
    pub deletions: u32,
    /// Hash del blob en el head (vacío si el archivo se borró).
    pub blob: String,
    pub state: ReviewFileStateDto,
}

/// F-33.3: lado del diff de un comentario (`right` = versión nueva).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewSideDto {
    Left,
    #[default]
    Right,
}

/// F-33.7: ¿se ha corregido lo comentado desde el commit del comentario?
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FixStatusDto {
    /// Hecho sobre el head actual: no hay nada que seguir.
    #[default]
    Current,
    /// Hay commits nuevos, pero no tocan las líneas comentadas.
    Pending,
    /// Las líneas comentadas cambiaron (o el archivo se borró) desde el comentario.
    PossiblyFixed,
    /// El commit del comentario no está en local.
    Unknown,
}

/// F-33.3/F-33.5: comentario de revisión (borrador local o publicado en la PR).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCommentDto {
    pub id: String,
    pub path: String,
    pub line: u32,
    pub side: ReviewSideDto,
    pub body: String,
    /// Commit head sobre el que se escribió.
    pub commit: String,
    /// `true` = borrador local; `false` = publicado en la forja.
    pub draft: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default)]
    pub created_at: String,
    pub fix_status: FixStatusDto,
}

/// F-33.1: revisión abierta: comparación, archivos con su estado y borradores.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewDto {
    pub target: ReviewTargetDto,
    pub base_hash: String,
    pub head_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_base: Option<String>,
    pub files: Vec<ReviewFileDto>,
    pub reviewed: u32,
    pub total: u32,
    pub drafts: Vec<ReviewCommentDto>,
}

/// F-33.1: abre (o recarga) la revisión de una PR o rama.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewOpen {
    pub repo: String,
    pub target: ReviewTargetDto,
}
message!(ReviewOpen, "review.open", Query, ReviewDto);

/// F-33.2: marca o desmarca un archivo como revisado en su blob actual.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkReviewFile {
    pub repo: String,
    pub target: ReviewTargetDto,
    pub path: String,
    pub blob: String,
    pub reviewed: bool,
}
message!(MarkReviewFile, "review.markFile", Command, ());

/// F-33.3: crea (sin `id`) o edita un borrador. Devuelve su id.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveReviewDraft {
    pub repo: String,
    pub target: ReviewTargetDto,
    #[serde(default)]
    pub id: Option<String>,
    pub path: String,
    pub line: u32,
    #[serde(default)]
    pub side: ReviewSideDto,
    pub body: String,
    /// Commit head sobre el que se comenta.
    pub commit: String,
}
message!(SaveReviewDraft, "review.saveDraft", Command, String);

/// F-33.3: elimina un borrador.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteReviewDraft {
    pub repo: String,
    pub target: ReviewTargetDto,
    pub id: String,
}
message!(DeleteReviewDraft, "review.deleteDraft", Command, ());

/// F-33.4: publica todos los borradores como una única revisión de la PR.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishReview {
    pub repo: String,
    pub target: ReviewTargetDto,
    /// Comentario general opcional.
    #[serde(default)]
    pub body: String,
}
message!(PublishReview, "review.publish", Command, ());

/// F-33.5: comentarios de revisión publicados en la PR, con su seguimiento frente al head.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewPrComments {
    pub repo: String,
    pub target: ReviewTargetDto,
}
message!(
    ReviewPrComments,
    "review.prComments",
    Query,
    Vec<ReviewCommentDto>
);

/// F-33.6: gravedad de un hallazgo de la IA.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewSeverityDto {
    #[default]
    Info,
    Warning,
    Error,
}

/// F-33.6: comentario sugerido por la IA (nunca se publica sin pasar a borrador).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSuggestionDto {
    pub path: String,
    pub line: u32,
    pub side: ReviewSideDto,
    pub severity: ReviewSeverityDto,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
}

/// F-33.6: «Revisar con IA» todo el cambio o un archivo (`path`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewWithAi {
    pub repo: String,
    pub target: ReviewTargetDto,
    #[serde(default)]
    pub path: Option<String>,
}
message!(ReviewWithAi, "review.ai", Query, Vec<ReviewSuggestionDto>);

// ───────────────────────────── Bisect guiado (F-35) ─────────────────────────────

/// F-35: veredicto de un commit en el bisect (`git bisect good|bad|skip`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BisectVerdictDto {
    Good,
    Bad,
    Skip,
}

/// F-35: commit mostrado en el bisect (candidato, rango pendiente o culpable).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BisectCommitDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
    /// ISO 8601.
    pub date: String,
}

/// F-35: una decisión del registro (`git bisect log`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BisectLogEntryDto {
    pub verdict: BisectVerdictDto,
    pub hash: String,
    pub summary: String,
}

/// F-35: estado del bisect del repositorio (lo guarda git en `.git/BISECT_*`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BisectStateDto {
    /// Hay un bisect en curso (aunque ya haya encontrado el culpable).
    pub active: bool,
    /// Rama o commit al que vuelve «Terminar/Abortar» (`.git/BISECT_START`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_head: Option<String>,
    /// Commit que toca probar ahora (HEAD), si el bisect no ha terminado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<BisectCommitDto>,
    /// Commit malo más reciente conocido.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bad: Option<String>,
    /// Commits marcados como buenos.
    #[serde(default)]
    pub good: Vec<String>,
    /// Rango pendiente: candidatos aún sin decidir (sin el malo ni los saltados), del más nuevo al más antiguo.
    #[serde(default)]
    pub pending: Vec<BisectCommitDto>,
    /// Número de candidatos pendientes (aunque `pending` se recorte).
    pub remaining: u32,
    /// Estimación de pasos que quedan, incluido el actual.
    pub steps: u32,
    /// Primer commit malo, cuando el bisect termina.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_bad: Option<BisectCommitDto>,
    /// Solo quedan commits saltados: el culpable es uno de estos.
    #[serde(default)]
    pub possible_first_bad: Vec<String>,
    /// Decisiones tomadas, en orden.
    #[serde(default)]
    pub log: Vec<BisectLogEntryDto>,
    /// `pending` se recortó al límite.
    #[serde(default)]
    pub truncated: bool,
}

/// F-35: validación del wizard antes de empezar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BisectCheckDto {
    pub good_hash: String,
    pub bad_hash: String,
    /// El bueno es ancestro del malo (requisito para empezar).
    pub good_is_ancestor: bool,
    /// Commits a revisar entre el bueno (excluido) y el malo (excluido).
    pub candidates: u32,
    /// Estimación de pasos para encontrar el culpable.
    pub steps: u32,
}

/// F-35: estado del bisect en curso (no muta).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcBisectState {
    pub repo: String,
}
message!(VcBisectState, "vc.bisectState", Query, BisectStateDto);

/// F-35: valida el par bueno/malo del wizard.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcBisectCheck {
    pub repo: String,
    pub good: String,
    pub bad: String,
}
message!(VcBisectCheck, "vc.bisectCheck", Query, BisectCheckDto);

/// F-35: `git bisect start <bad> <good>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartBisect {
    pub repo: String,
    pub good: String,
    pub bad: String,
}
message!(StartBisect, "vc.bisectStart", Command, ());

/// F-35: marca el candidato actual (`git bisect good|bad|skip`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkBisect {
    pub repo: String,
    pub verdict: BisectVerdictDto,
}
message!(MarkBisect, "vc.bisectMark", Command, ());

/// F-35: termina o aborta el bisect y vuelve al HEAD previo (`git bisect reset`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResetBisect {
    pub repo: String,
}
message!(ResetBisect, "vc.bisectReset", Command, ());

// ───────────────────────────── Archivar y notas (F-38) ─────────────────────────────

/// F-38.1: formato del comprimido de `git archive`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArchiveFormatDto {
    #[default]
    Zip,
    TarGz,
}

/// F-38.1: exporta el árbol de una rama, tag o commit con `git archive` (nunca incluye `.git`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveRef {
    pub repo: String,
    /// Rama, tag o commit.
    pub reference: String,
    pub format: ArchiveFormatDto,
    /// Carpeta raíz dentro del comprimido (vacía = sin prefijo).
    #[serde(default)]
    pub prefix: String,
    /// Carpeta de destino elegida con el diálogo nativo.
    pub directory: String,
    /// Nombre del archivo (sin carpetas).
    pub file_name: String,
    /// Patrones a excluir (pathspec `:(exclude)`).
    #[serde(default)]
    pub excludes: Vec<String>,
    /// Sobrescribir si el archivo ya existe.
    #[serde(default)]
    pub overwrite: bool,
}

/// F-38.1: resultado del archivado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveResultDto {
    pub path: String,
    pub size_bytes: u64,
}
message!(ArchiveRef, "vc.archive", Command, ArchiveResultDto);

/// F-38.2: nota de un commit en `refs/notes/commits` (`None` si no tiene).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcCommitNote {
    pub repo: String,
    pub hash: String,
}
message!(VcCommitNote, "vc.notes.show", Query, Option<String>);

/// F-38.3: añade o reemplaza la nota de un commit (no crea commits en la rama).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetCommitNote {
    pub repo: String,
    pub hash: String,
    pub text: String,
}
message!(SetCommitNote, "vc.notes.set", Command, ());

/// F-38.3: elimina la nota de un commit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveCommitNote {
    pub repo: String,
    pub hash: String,
}
message!(RemoveCommitNote, "vc.notes.remove", Command, ());

/// F-38.4: commit con nota.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitNoteDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
    /// ISO 8601 (fecha de autor del commit).
    pub date: String,
    pub note: String,
}

/// F-38.4: commits con nota en `refs/notes/commits`, del más reciente al más antiguo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcNotes {
    pub repo: String,
}
message!(VcNotes, "vc.notes.list", Query, Vec<CommitNoteDto>);

/// F-38.5: publica las notas (`git push <remoto> refs/notes/*:refs/notes/*`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushNotes {
    pub repo: String,
    pub remote: String,
}
message!(PushNotes, "vc.notes.push", Command, ());

// ───────────────────────────── Parches (F-36) ─────────────────────────────

/// F-36.1: qué commits se exportan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PatchRangeDto {
    /// Un solo commit (`git format-patch -1 <rev>`).
    Commit { rev: String },
    /// Los commits de `to` que no están en `from` (`from..to`); una rama es `base..rama`.
    Range { from: String, to: String },
}

/// F-36: archivo tocado por un parche, con líneas añadidas y quitadas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchFileDto {
    pub path: String,
    pub additions: u32,
    pub deletions: u32,
    #[serde(default)]
    pub binary: bool,
}

/// F-36: commit de un parche (al exportar lleva `hash`; al importar sale de las cabeceras del correo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchCommitDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    pub subject: String,
    pub author_name: String,
    pub author_email: String,
    /// ISO 8601 al exportar; la cabecera `Date:` tal cual al importar.
    pub date: String,
    pub files: Vec<PatchFileDto>,
}

/// F-36.1: commits que se exportarían.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcPatchExportPreview {
    pub repo: String,
    pub range: PatchRangeDto,
}
message!(
    VcPatchExportPreview,
    "vc.patchExportPreview",
    Query,
    Vec<PatchCommitDto>
);

/// F-36.1: archivos escritos por la exportación.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchExportDto {
    pub files: Vec<String>,
    pub commits: u32,
}

/// F-36.1: exporta con `git format-patch` a una carpeta (un `.patch` único o serie numerada).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcExportPatches {
    pub repo: String,
    pub range: PatchRangeDto,
    pub out_dir: String,
    pub single_file: bool,
    /// Nombre del archivo único (sin carpeta); si falta se deduce del primer commit.
    #[serde(default)]
    pub file_name: Option<String>,
}
message!(VcExportPatches, "vc.exportPatches", Command, PatchExportDto);

/// F-36.2: de dónde sale el parche que se importa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PatchSourceDto {
    /// Archivos `.patch`/`.mbox`/`.diff` elegidos con el diálogo nativo.
    Files { paths: Vec<String> },
    /// Texto pegado desde el portapapeles.
    Text { content: String },
}

/// F-36.3: cómo se aplica.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PatchApplyModeDto {
    /// `git am --3way`: crea los commits conservando el autor original.
    Am,
    /// `git apply`: solo cambia el árbol de trabajo.
    Apply,
}

/// F-36.2: previsualización de un parche antes de aplicarlo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchPreviewDto {
    /// Commits con cabeceras de correo (vacío si es un diff sin cabeceras).
    pub commits: Vec<PatchCommitDto>,
    /// Archivos de todo el parche (agregados).
    pub files: Vec<PatchFileDto>,
    /// Tiene cabeceras `From:`/`Subject:`: se puede aplicar con `git am`.
    pub is_mailbox: bool,
    /// `git apply --check` no encontró problemas.
    pub applies: bool,
    /// Archivos que `git apply --check` señala como conflictivos.
    pub conflicting_files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_message: Option<String>,
}

/// F-36.2: lee y comprueba un parche sin tocar el repositorio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcPreviewPatch {
    pub repo: String,
    pub source: PatchSourceDto,
}
message!(VcPreviewPatch, "vc.previewPatch", Query, PatchPreviewDto);

/// F-36.3: aplica un parche; con `am` puede quedar en curso por conflictos.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcApplyPatch {
    pub repo: String,
    pub source: PatchSourceDto,
    pub mode: PatchApplyModeDto,
}
message!(VcApplyPatch, "vc.applyPatch", Command, OperationOutcomeDto);

/// F-36.2: diálogo nativo para elegir parches (solo la app). Vacío si se cancela.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickPatchFiles {
    #[serde(default)]
    pub title: Option<String>,
}
message!(PickPatchFiles, "shell.pickPatchFiles", Query, Vec<String>);

// ───────────────────────────── F-37: visor de imágenes y binarios ─────────────────────────────

/// F-37.4: tamaño máximo (bytes) de un lado que se lee para previsualizarlo. Por encima, solo
/// metadatos y la acción «Abrir en el visor del sistema».
pub const BLOB_PREVIEW_LIMIT: u64 = 10 * 1024 * 1024;

/// F-37: de dónde sale un lado del diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BlobSideDto {
    /// Versión en una revisión (`git cat-file` de `<rev>:<ruta>`).
    Rev { rev: String },
    /// Versión preparada en el índice (`:<ruta>`).
    Index,
    /// Archivo del árbol de trabajo en disco.
    WorkTree,
}

/// F-37: clase de contenido detectada (por cabecera y extensión).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlobKindDto {
    Image,
    Binary,
    Text,
    /// Puntero de Git LFS (el contenido real no está en el repositorio, #206).
    LfsPointer,
}

/// F-37.5: metadatos de un puntero de Git LFS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LfsPointerDto {
    pub oid: String,
    pub size: u64,
}

/// F-37: un lado de un archivo binario o imagen en un diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlobDto {
    pub path: String,
    /// `false` si el lado no existe (archivo añadido o borrado).
    pub exists: bool,
    pub size: u64,
    pub mime: String,
    pub kind: BlobKindDto,
    /// Formato de imagen legible (`PNG`, `JPEG`…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Hash corto del blob (7 caracteres).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short_hash: Option<String>,
    /// Contenido en base64, solo para imágenes dentro del límite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    /// Supera [`BLOB_PREVIEW_LIMIT`]: no se lee el contenido.
    #[serde(default)]
    pub too_large: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lfs: Option<LfsPointerDto>,
}

/// F-37: un lado (revisión, índice o disco) de un archivo para el visor de binarios.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcBlob {
    pub repo: String,
    pub path: String,
    pub side: BlobSideDto,
}
message!(VcBlob, "vc.blob", Query, BlobDto);

/// F-37.4: abre un lado en el visor del sistema (las revisiones se copian a un temporal).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenBlob {
    pub repo: String,
    pub path: String,
    pub side: BlobSideDto,
}
message!(OpenBlob, "shell.openBlob", Command, ());

#[cfg(test)]
mod f_37_tests {
    use super::*;

    #[test]
    fn f_37_el_lado_del_blob_viaja_etiquetado() {
        let rev = serde_json::to_string(&BlobSideDto::Rev { rev: "HEAD".into() }).unwrap();
        assert_eq!(rev, r#"{"kind":"rev","rev":"HEAD"}"#);
        assert_eq!(
            serde_json::to_string(&BlobSideDto::WorkTree).unwrap(),
            r#"{"kind":"workTree"}"#
        );
        assert_eq!(
            serde_json::from_str::<BlobSideDto>(r#"{"kind":"index"}"#).unwrap(),
            BlobSideDto::Index
        );
        assert_eq!(
            serde_json::to_value(BlobKindDto::LfsPointer).unwrap(),
            "lfsPointer"
        );
    }

    #[test]
    fn f_37_un_blob_ausente_no_serializa_campos_vacios() {
        let dto: BlobDto = serde_json::from_str(
            r#"{"path":"a.png","exists":false,"size":0,"mime":"image/png","kind":"image"}"#,
        )
        .unwrap();
        assert!(!dto.too_large);
        let json = serde_json::to_string(&dto).unwrap();
        assert!(!json.contains("data"), "{json}");
        assert!(!json.contains("lfs"), "{json}");
    }
}

// ─────────────────── Configuración de git y herramientas externas (F-39) ───────────────────

/// F-39.1: ámbito editable de la configuración de git.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GitConfigScope {
    #[default]
    Global,
    Local,
}

/// F-39.1: entrada de `git config --list --show-origin`. Un valor sensible llega redactado.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitConfigEntryDto {
    pub key: String,
    /// Valor tal cual o redactado si `sensitive`.
    #[serde(default)]
    pub value: String,
    /// Archivo de origen (`/home/ana/.gitconfig`).
    #[serde(default)]
    pub origin: String,
    pub scope: GitConfigScope,
    /// El valor se ha redactado: editarlo exige escribir uno nuevo.
    #[serde(default)]
    pub sensitive: bool,
    /// No se puede editar ni borrar desde Arka (`credential.helper`, claves con credenciales).
    #[serde(default)]
    pub read_only: bool,
    /// Es el valor que usa git (no lo anula otro ámbito ni una aparición posterior).
    #[serde(default)]
    pub effective: bool,
}

/// F-39.4: valor efectivo de una clave y el ámbito que lo aporta (`system`, `global`, `local`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitConfigEffectiveDto {
    pub key: String,
    pub value: String,
    pub scope: String,
    #[serde(default)]
    pub sensitive: bool,
}

/// F-39.4: clave definida en global y en local con valores distintos (gana local).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitConfigConflictDto {
    pub key: String,
    pub global_value: String,
    pub local_value: String,
}

/// F-39.1: configuración global y, si hay repositorio, local.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitConfigDto {
    pub global: Vec<GitConfigEntryDto>,
    #[serde(default)]
    pub local: Vec<GitConfigEntryDto>,
    /// Se ha leído la configuración local de un repositorio.
    #[serde(default)]
    pub has_local: bool,
    #[serde(default)]
    pub effective: Vec<GitConfigEffectiveDto>,
    #[serde(default)]
    pub conflicts: Vec<GitConfigConflictDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GitConfig {
    /// Repositorio para la pestaña local; `None` = solo global.
    #[serde(default)]
    pub repo: Option<String>,
}
message!(GitConfig, "gitConfig.list", Query, GitConfigDto);

/// F-39.2: `git config --global|--local <clave> <valor>`. El valor nunca aparece en `Debug`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetGitConfig {
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub scope: GitConfigScope,
    pub key: String,
    #[serde(default)]
    pub value: String,
}
message!(SetGitConfig, "gitConfig.set", Command, ());

impl std::fmt::Debug for SetGitConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetGitConfig")
            .field("repo", &self.repo)
            .field("scope", &self.scope)
            .field("key", &self.key)
            .field("value", &"***")
            .finish()
    }
}

/// F-39.2: `git config --global|--local --unset-all <clave>` (tras confirmación en la UI).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnsetGitConfig {
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub scope: GitConfigScope,
    pub key: String,
}
message!(UnsetGitConfig, "gitConfig.unset", Command, ());

/// F-39.5: herramienta de `git difftool|mergetool --tool-help`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalToolDto {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Instalada (git la puede lanzar).
    #[serde(default)]
    pub available: bool,
    /// Definida por el usuario con `difftool.<nombre>.cmd` / `mergetool.<nombre>.cmd`.
    #[serde(default)]
    pub user_defined: bool,
}

/// F-39.5: herramientas detectadas y las preferidas (`diff.tool` / `merge.tool` efectivos).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalToolsDto {
    pub diff_tools: Vec<ExternalToolDto>,
    pub merge_tools: Vec<ExternalToolDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_tool: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExternalTools {
    #[serde(default)]
    pub repo: Option<String>,
}
message!(
    ExternalTools,
    "gitConfig.externalTools",
    Query,
    ExternalToolsDto
);

/// F-39.6: abre el diff de un archivo en la herramienta externa (`git difftool`, proceso aparte).
/// Sin `commit`: cambios del árbol de trabajo (`staged` = preparados). Con `commit`: ese commit
/// contra `parent` (o su primer padre).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenDiffTool {
    pub repo: String,
    pub path: String,
    #[serde(default)]
    pub staged: bool,
    #[serde(default)]
    pub commit: Option<String>,
    #[serde(default)]
    pub parent: Option<String>,
}
message!(OpenDiffTool, "gitConfig.openDiffTool", Command, ());

/// F-39.6: abre un archivo en conflicto en la herramienta externa (`git mergetool`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenMergeTool {
    pub repo: String,
    pub path: String,
}
message!(OpenMergeTool, "gitConfig.openMergeTool", Command, ());

// ───────────────────────────── Sparse checkout y clonado parcial (F-40) ─────────────────────────────

/// F-40.1: filtro de clonado parcial (`git clone --filter=…`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PartialCloneFilterDto {
    /// `--filter=blob:none`: historial completo, contenidos bajo demanda.
    BlobNone,
    /// `--filter=tree:0`: ni árboles ni contenidos hasta que hagan falta.
    TreeZero,
}

impl PartialCloneFilterDto {
    /// Valor del argumento `--filter=` de git.
    pub fn git_spec(self) -> &'static str {
        match self {
            Self::BlobNone => "blob:none",
            Self::TreeZero => "tree:0",
        }
    }
}

/// F-40.2: modo del working tree (completo, parcial, sparse o ambos).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CheckoutModeDto {
    #[default]
    Full,
    Partial,
    Sparse,
    PartialSparse,
}

/// F-40.2: estado de sparse checkout y clonado parcial del worktree.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SparseCheckoutDto {
    pub mode: CheckoutModeDto,
    /// `core.sparseCheckout`.
    pub sparse: bool,
    /// `core.sparseCheckoutCone` (solo se gestionan patrones cone).
    #[serde(default)]
    pub cone: bool,
    /// `remote.<r>.partialclonefilter` del primer remoto que lo tenga.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partial_filter: Option<String>,
    /// Remoto promisor (el del filtro).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partial_remote: Option<String>,
    /// Carpetas incluidas (`git sparse-checkout list`); vacío si no es sparse.
    #[serde(default)]
    pub paths: Vec<String>,
    /// Carpetas de primer nivel de HEAD (para mostrar cuáles están presentes).
    #[serde(default)]
    pub top_level: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcSparseCheckout {
    pub repo: String,
}
message!(VcSparseCheckout, "vc.sparse", Query, SparseCheckoutDto);

/// F-40.3: qué cambia al aplicar un conjunto de rutas (o al desactivar con `paths: None`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SparsePreviewDto {
    /// Carpetas de primer nivel que aparecen.
    #[serde(default)]
    pub appear: Vec<String>,
    /// Carpetas de primer nivel que desaparecen.
    #[serde(default)]
    pub disappear: Vec<String>,
    /// Archivos con cambios sin commit que quedarían fuera del conjunto.
    #[serde(default)]
    pub at_risk: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcSparsePreview {
    pub repo: String,
    /// `None` = desactivar sparse (todo vuelve a aparecer).
    #[serde(default)]
    pub paths: Option<Vec<String>>,
}
message!(
    VcSparsePreview,
    "vc.sparse.preview",
    Query,
    SparsePreviewDto
);

/// F-40.3: sustituye el conjunto de carpetas (`git sparse-checkout set --cone`).
/// Si hay cambios sin commit fuera del nuevo conjunto exige `confirmed`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetSparsePaths {
    pub repo: String,
    pub paths: Vec<String>,
    #[serde(default)]
    pub confirmed: bool,
}
message!(SetSparsePaths, "vc.sparse.set", Command, ());

/// F-40.3: añade carpetas al conjunto (`git sparse-checkout add`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddSparsePaths {
    pub repo: String,
    pub paths: Vec<String>,
}
message!(AddSparsePaths, "vc.sparse.add", Command, ());

/// F-40.4: activa (equivale a `init --cone` sin patrones previos) o desactiva (`disable`).
/// Activar deja solo los archivos de la raíz: con cambios fuera exige `confirmed`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetSparseEnabled {
    pub repo: String,
    pub enabled: bool,
    #[serde(default)]
    pub confirmed: bool,
}
message!(SetSparseEnabled, "vc.sparse.setEnabled", Command, ());

// ───────────────────────────── Mejoras de código con IA (F-41) ─────────────────────────────

/// F-41.1: qué se analiza: un commit o un rango (PR, rama frente a su base o comparación).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ImprovementTargetDto {
    Commit { hash: String },
    Range(ReviewTargetDto),
}

/// F-41.3: categoría de un hallazgo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ImprovementCategoryDto {
    Simplification,
    Readability,
    Performance,
    Errors,
    Security,
    Tests,
    Architecture,
}

/// F-41.3: severidad de un hallazgo (de más a menos importante).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ImprovementSeverityDto {
    Important,
    Minor,
    Nit,
}

/// F-41.3: el hallazgo se apoya en el diff (`evidence`) o es una inferencia del modelo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FindingBasisDto {
    Evidence,
    #[default]
    Inference,
}

/// F-41.3: mejora propuesta por la IA (nunca se aplica sola).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImprovementFindingDto {
    pub id: String,
    pub category: ImprovementCategoryDto,
    pub severity: ImprovementSeverityDto,
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    pub message: String,
    /// Diff unificado sugerido, ya normalizado (cabeceras `---`/`+++`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_diff: Option<String>,
    pub basis: FindingBasisDto,
}

/// F-41.5: probabilidad estimada de que un bloque lo haya generado una IA (heurística, no prueba).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AiLikelihoodDto {
    Low,
    Medium,
    High,
}

/// F-41.5: de dónde sale la estimación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AiSignalSourceDto {
    /// Trailers o marcas de herramientas en los mensajes de commit.
    Metadata,
    /// Juicio del modelo sobre el estilo del bloque.
    Model,
}

/// F-41.5: estimación por archivo o bloque con las señales que la explican.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiCodeEstimateDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_line: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_line: Option<u32>,
    pub likelihood: AiLikelihoodDto,
    pub source: AiSignalSourceDto,
    pub signals: Vec<String>,
}

/// F-41.2: lo que se enviaría al proveedor, para confirmarlo antes de gastar tokens.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImprovementsPlanDto {
    /// Archivos que se envían.
    pub files: Vec<String>,
    /// Líneas añadidas o borradas que se envían.
    pub lines: u32,
    /// Caracteres del prompt completo.
    pub chars: u32,
    /// Tokens aproximados de entrada (~4 caracteres por token).
    pub tokens: u64,
    pub provider: String,
    pub model: String,
    /// Archivos que nunca se envían (política de secretos, lockfiles, binarios).
    pub omitted: Vec<String>,
    /// Archivos recortados por el presupuesto (se analiza solo el principio).
    pub truncated: Vec<String>,
    /// Hay memoria del repositorio indexada que se adjunta como contexto.
    pub memory: bool,
}

/// F-41.3/F-41.5: resultado del análisis.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImprovementsReportDto {
    pub findings: Vec<ImprovementFindingDto>,
    pub ai_estimates: Vec<AiCodeEstimateDto>,
    pub analyzed: Vec<String>,
    pub omitted: Vec<String>,
    pub truncated: Vec<String>,
    /// Commit head analizado (para convertir hallazgos en borradores de F-33).
    pub head_hash: String,
    pub ai_detection: bool,
}

/// F-41.2: estimación de archivos, líneas y tokens sin llamar al modelo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanImprovements {
    pub repo: String,
    pub target: ImprovementTargetDto,
}
message!(
    PlanImprovements,
    "review.improvements.plan",
    Query,
    ImprovementsPlanDto
);

/// F-41.3: analiza mejoras (y, si se pide, la estimación de código generado por IA).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzeImprovements {
    pub repo: String,
    pub target: ImprovementTargetDto,
    #[serde(default)]
    pub detect_ai: bool,
}
message!(
    AnalyzeImprovements,
    "review.improvements.analyze",
    Query,
    ImprovementsReportDto
);

/// F-41.3: progreso de `review.improvements.analyze` por `dispatch_stream`; cada fragmento es este JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ImprovementsProgressDto {
    /// Texto de la respuesta (JSON parcial con los hallazgos).
    Text { text: String },
    /// El modelo razona antes de responder: caracteres de este fragmento de razonamiento.
    Thinking { chars: u32 },
}

/// F-41.4: resultado de `git apply --check` sobre el working tree.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedPatchCheckDto {
    pub ok: bool,
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// F-41.4: comprueba si el diff sugerido se puede aplicar (no toca nada).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckSuggestedPatch {
    pub repo: String,
    pub patch: String,
}
message!(
    CheckSuggestedPatch,
    "review.patch.check",
    Query,
    SuggestedPatchCheckDto
);

/// F-41.4: aplica el diff sugerido al working tree (sin commit), tras confirmación en la UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplySuggestedPatch {
    pub repo: String,
    pub patch: String,
}
message!(ApplySuggestedPatch, "review.patch.apply", Command, ());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_34_el_resultado_de_buscar_actualizaciones_se_etiqueta_por_estado() {
        let available = UpdateCheckDto::Available {
            current: "0.12.0".into(),
            version: "0.13.0".into(),
            notes: Some("- Nuevo".into()),
            date: None,
        };
        assert_eq!(
            serde_json::to_value(&available).unwrap(),
            serde_json::json!({"status":"available","current":"0.12.0","version":"0.13.0","notes":"- Nuevo"})
        );
        let unsupported = UpdateCheckDto::Unsupported {
            current: "0.12.0".into(),
            reason: UpdateUnsupportedReason::PackageManager,
        };
        assert_eq!(
            serde_json::to_value(&unsupported).unwrap(),
            serde_json::json!({"status":"unsupported","current":"0.12.0","reason":"packageManager"})
        );
        let back: UpdateCheckDto =
            serde_json::from_str(r#"{"status":"notConfigured","current":"0.12.0"}"#).unwrap();
        assert_eq!(
            back,
            UpdateCheckDto::NotConfigured {
                current: "0.12.0".into()
            }
        );
        let progress = UpdateProgressDto {
            downloaded: 10,
            total: Some(100),
            percent: Some(10),
        };
        assert_eq!(
            serde_json::to_string(&progress).unwrap(),
            r#"{"downloaded":10,"total":100,"percent":10}"#
        );
        assert_eq!(CheckForUpdates::TYPE, "updates.check");
        assert_eq!(InstallUpdate::KIND, MessageKind::Command);
    }

    #[test]
    fn f_34_buscar_al_arrancar_viene_activado_y_es_compatible() {
        assert!(AppSettingsDto::default().check_updates_on_start);
        let legacy: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert!(legacy.check_updates_on_start);
        let off: SettingsPatch = serde_json::from_str(r#"{"checkUpdatesOnStart":false}"#).unwrap();
        assert_eq!(off.check_updates_on_start, Some(false));
    }

    #[test]
    fn f_42_8_arrancar_con_el_sistema_viene_desactivado_y_tiene_su_command() {
        assert!(!AppSettingsDto::default().launch_at_login);
        let legacy: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert!(!legacy.launch_at_login);
        let on: SetLaunchAtLogin = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
        assert!(on.enabled);
        assert_eq!(SetLaunchAtLogin::TYPE, "settings.setLaunchAtLogin");
        assert_eq!(SetLaunchAtLogin::KIND, MessageKind::Command);
    }

    #[test]
    fn f_42_al_cerrar_la_ventana_sigue_en_segundo_plano_por_defecto_y_es_compatible() {
        assert_eq!(
            AppSettingsDto::default().close_behavior,
            CloseBehavior::Background
        );
        let legacy: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert_eq!(legacy.close_behavior, CloseBehavior::Background);
        let quit: SettingsPatch = serde_json::from_str(r#"{"closeBehavior":"quit"}"#).unwrap();
        assert_eq!(quit.close_behavior, Some(CloseBehavior::Quit));
        assert_eq!(
            serde_json::to_string(&CloseBehavior::Background).unwrap(),
            r#""background""#
        );
        assert!(serde_json::from_str::<SettingsPatch>(r#"{"closeBehavior":"minimize"}"#).is_err());
    }

    #[test]
    fn la_ventana_del_asistente_tiene_una_etiqueta_estable_y_valida_por_repo() {
        let a = assistant_window_label("/home/ana/código/arka");
        assert_eq!(a, assistant_window_label("/home/ana/código/arka"));
        assert_ne!(a, assistant_window_label("/home/ana/código/otro"));
        assert!(a.starts_with("assistant-"));
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    }

    #[test]
    fn la_url_de_la_ventana_del_asistente_conserva_el_repo() {
        for repo in [
            "/home/ana/arka",
            "C:\\Users\\Ana\\mis repos\\app&co",
            "/tmp/ñandú/100%?#=+",
        ] {
            let url = assistant_window_url(repo);
            assert!(url.starts_with("index.html?assistant="));
            let query = url.trim_start_matches("index.html");
            assert_eq!(assistant_repo_from_query(query).as_deref(), Some(repo));
        }
    }

    #[test]
    fn sin_parametro_de_asistente_es_la_ventana_principal() {
        assert_eq!(assistant_repo_from_query(""), None);
        assert_eq!(assistant_repo_from_query("?otra=1"), None);
        assert_eq!(assistant_repo_from_query("?assistant="), None);
        assert_eq!(assistant_repo_from_query("?assistant=%ZZ"), None);
    }

    #[test]
    fn los_tipos_de_mensaje_son_unicos() {
        let types = [
            ForgeAccounts::TYPE,
            ConnectForge::TYPE,
            DisconnectForge::TYPE,
            ForgeRepositories::TYPE,
            SshConnections::TYPE,
            SaveSshConnection::TYPE,
            DeleteSshConnection::TYPE,
            TestSshConnection::TYPE,
            SshListDirectory::TYPE,
            SshFindRepositories::TYPE,
            SshRepositories::TYPE,
            AddSshRepositories::TYPE,
            RemoveSshRepository::TYPE,
            SshCloneRepository::TYPE,
            SshRepositoryStatus::TYPE,
            SystemEnvironment::TYPE,
            SystemVolumes::TYPE,
            ThirdPartyTools::TYPE,
            InstallThirdPartyTool::TYPE,
            EngramStatus::TYPE,
            EngramObservations::TYPE,
            EngramStart::TYPE,
            AuditLogEntries::TYPE,
            ClearAuditLog::TYPE,
            GetSettings::TYPE,
            UpdateSettings::TYPE,
            WorkspaceRecents::TYPE,
            WorkspaceSnapshot::TYPE,
            WorkspaceInspect::TYPE,
            ValidateCloneUrl::TYPE,
            OpenRepository::TYPE,
            InitRepository::TYPE,
            CloneRepository::TYPE,
            ToggleFavorite::TYPE,
            RemoveRecent::TYPE,
            WorkspaceGroups::TYPE,
            SaveProjectGroup::TYPE,
            DeleteProjectGroup::TYPE,
            AssignProjectGroup::TYPE,
            ScanWorkspaceFolder::TYPE,
            AddWorkspaceRepositories::TYPE,
            VcHistory::TYPE,
            VcCommitDetail::TYPE,
            VcCommitFileDiff::TYPE,
            VcFileHistory::TYPE,
            VcBlame::TYPE,
            VcStatus::TYPE,
            VcDiff::TYPE,
            VcFileDiff::TYPE,
            ApplyDiffSelection::TYPE,
            VcRepoSize::TYPE,
            VcBranches::TYPE,
            VcAuthors::TYPE,
            ValidateBranchName::TYPE,
            ValidateCommitMessage::TYPE,
            Stage::TYPE,
            Unstage::TYPE,
            Discard::TYPE,
            Commit::TYPE,
            Checkout::TYPE,
            CreateBranch::TYPE,
            DeleteBranch::TYPE,
            Fetch::TYPE,
            Pull::TYPE,
            Push::TYPE,
            VcRemotes::TYPE,
            ValidateRemote::TYPE,
            VcForcePushPreview::TYPE,
            ForcePush::TYPE,
            AddRemote::TYPE,
            RenameRemote::TYPE,
            SetRemoteUrl::TYPE,
            RemoveRemote::TYPE,
            Stash::TYPE,
            StashPop::TYPE,
            VcStashes::TYPE,
            VcStashDiff::TYPE,
            StashApply::TYPE,
            StashDrop::TYPE,
            VcTags::TYPE,
            VcPublishedTags::TYPE,
            CreateTag::TYPE,
            DeleteTag::TYPE,
            PushTags::TYPE,
            VcWorktrees::TYPE,
            VcWorktreeLocation::TYPE,
            VcWorktreeSuggestedPath::TYPE,
            VcValidateWorktreeCreate::TYPE,
            VcWorktreeDeletePreview::TYPE,
            VcWorktreePrunePreview::TYPE,
            CreateWorktree::TYPE,
            RemoveWorktree::TYPE,
            RemoveAllWorktrees::TYPE,
            LockWorktree::TYPE,
            UnlockWorktree::TYPE,
            PruneWorktrees::TYPE,
            SetWorktreeRepoBase::TYPE,
            SetWorktreeColor::TYPE,
            EnsureWorktreeColors::TYPE,
            OptimizeRepository::TYPE,
            VcRepoHealth::TYPE,
            VcRepoSizeHistory::TYPE,
            RecordRepoSizeSample::TYPE,
            VcFsck::TYPE,
            VcMaintenanceStatus::TYPE,
            PruneRemote::TYPE,
            RunMaintenance::TYPE,
            StartMaintenance::TYPE,
            StopMaintenance::TYPE,
            ClearStaleLock::TYPE,
            VcMergePreview::TYPE,
            Merge::TYPE,
            VcRebasePreview::TYPE,
            Rebase::TYPE,
            VcValidateRebasePlan::TYPE,
            CherryPick::TYPE,
            Revert::TYPE,
            Reset::TYPE,
            VcResetPreview::TYPE,
            ContinueOperation::TYPE,
            AbortOperation::TYPE,
            SkipOperation::TYPE,
            VcConflictFile::TYPE,
            SaveConflictResolution::TYPE,
            MarkConflictResolved::TYPE,
            VcConflictSession::TYPE,
            VcConflictResultDiff::TYPE,
            InsightsActivity::TYPE,
            ListProfiles::TYPE,
            CurrentIdentity::TYPE,
            SaveProfile::TYPE,
            DeleteProfile::TYPE,
            SaveRule::TYPE,
            DeleteRule::TYPE,
            ApplyProfile::TYPE,
            AutoApplyIdentity::TYPE,
            ImportGlobalIdentity::TYPE,
            SetGlobalProfile::TYPE,
            SyncGlobalIdentity::TYPE,
            AiSettings::TYPE,
            ListModels::TYPE,
            GenerateCommitMessage::TYPE,
            ExplainCommit::TYPE,
            GeneratePullRequest::TYPE,
            Chat::TYPE,
            SuggestConflictResolution::TYPE,
            ResolveAllConflicts::TYPE,
            ChatContextPreview::TYPE,
            RenderChatPrompt::TYPE,
            ChatPrompts::TYPE,
            SaveChatPrompt::TYPE,
            DeleteChatPrompt::TYPE,
            ChatHistoryList::TYPE,
            ChatHistoryGet::TYPE,
            ChatHistorySave::TYPE,
            ChatHistoryDelete::TYPE,
            ConfigureProvider::TYPE,
            RemoveProviderKey::TYPE,
            UpdateAiPreferences::TYPE,
            TestConnection::TYPE,
            GhStatus::TYPE,
            GhPullRequests::TYPE,
            GhPullRequest::TYPE,
            GhCreatePullRequest::TYPE,
            GhCheckoutPullRequest::TYPE,
            GhIssues::TYPE,
            GhIssue::TYPE,
            GhCreateIssue::TYPE,
            GhCreateIssueBranch::TYPE,
            GhRepositories::TYPE,
            GhOwners::TYPE,
            GhCreateRepository::TYPE,
            GhNotifications::TYPE,
            GhMarkNotificationRead::TYPE,
            GhMarkAllNotificationsRead::TYPE,
            PickDirectory::TYPE,
            OpenExternal::TYPE,
            NotifySystem::TYPE,
            ShowInFolder::TYPE,
            OpenAssistantWindow::TYPE,
            OpenSystemTerminal::TYPE,
            // F-25
            VcReflog::TYPE,
            RestoreRef::TYPE,
            VcRefDiff::TYPE,
            VcLostCommits::TYPE,
            ExpireReflog::TYPE,
            VcUndoPreview::TYPE,
            UndoLastOperation::TYPE,
            VcReflogExpiry::TYPE,
            VcRecoverPreview::TYPE,
            RecoverState::TYPE,
            // F-26
            VcSubmodules::TYPE,
            UpdateSubmodules::TYPE,
            SyncSubmodules::TYPE,
            VcSubmoduleAddPreview::TYPE,
            AddSubmodule::TYPE,
            VcSubmoduleRemovePreview::TYPE,
            RemoveSubmodule::TYPE,
            VcSubmoduleRemotePreview::TYPE,
            UpdateSubmoduleRemote::TYPE,
            VcLfsStatus::TYPE,
            LfsPull::TYPE,
            LfsFetch::TYPE,
            VcLfsFsck::TYPE,
            VcLargeFiles::TYPE,
            VcLfsTrackPreview::TYPE,
            ConfigureLfs::TYPE,
            VcIgnorePreview::TYPE,
            IgnorePath::TYPE,
            VcHooks::TYPE,
            VcHookContent::TYPE,
            SetHookEnabled::TYPE,
            RunHook::TYPE,
            InstallSampleHook::TYPE,
            // F-31
            VcCommitSignatures::TYPE,
            VcCommitSignature::TYPE,
            VcTagSignatures::TYPE,
            VcTrustedKeys::TYPE,
            // F-30
            VcCompareRefs::TYPE,
            VcCompareFileDiff::TYPE,
            VcRulesFile::TYPE,
            SaveRulesFile::TYPE,
            VcRulesPreview::TYPE,
            VcTrackedIgnored::TYPE,
            UntrackPaths::TYPE,
            // F-32
            SshKeys::TYPE,
            GenerateSshKey::TYPE,
            SshPublicKey::TYPE,
            AddSshKeyToAgent::TYPE,
            TestSshKey::TYPE,
            UploadSshKeyToGitHub::TYPE,
            ImportSshKey::TYPE,
            DeleteSshKey::TYPE,
            // F-33
            ReviewOpen::TYPE,
            MarkReviewFile::TYPE,
            SaveReviewDraft::TYPE,
            DeleteReviewDraft::TYPE,
            PublishReview::TYPE,
            ReviewPrComments::TYPE,
            ReviewWithAi::TYPE,
            // F-35
            VcBisectState::TYPE,
            VcBisectCheck::TYPE,
            StartBisect::TYPE,
            MarkBisect::TYPE,
            ResetBisect::TYPE,
            // F-38
            ArchiveRef::TYPE,
            VcCommitNote::TYPE,
            SetCommitNote::TYPE,
            RemoveCommitNote::TYPE,
            VcNotes::TYPE,
            PushNotes::TYPE,
            // F-36
            VcPatchExportPreview::TYPE,
            VcExportPatches::TYPE,
            VcPreviewPatch::TYPE,
            VcApplyPatch::TYPE,
            PickPatchFiles::TYPE,
            // F-39
            GitConfig::TYPE,
            SetGitConfig::TYPE,
            UnsetGitConfig::TYPE,
            ExternalTools::TYPE,
            OpenDiffTool::TYPE,
            OpenMergeTool::TYPE,
            // F-40
            VcSparseCheckout::TYPE,
            VcSparsePreview::TYPE,
            SetSparsePaths::TYPE,
            AddSparsePaths::TYPE,
            SetSparseEnabled::TYPE,
            // F-41
            PlanImprovements::TYPE,
            AnalyzeImprovements::TYPE,
            CheckSuggestedPatch::TYPE,
            ApplySuggestedPatch::TYPE,
        ];
        let mut sorted = types.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), types.len(), "hay TYPE duplicados");
    }

    #[test]
    fn f_07_6_la_sesion_de_conflictos_serializa_en_camel_case() {
        let dto = ConflictSessionDto {
            operation: Some(RepoOperation::Rebase),
            branch: Some("feature".into()),
            step: Some(OperationStepDto {
                current: 3,
                total: 7,
            }),
            commit_summary: Some("feat: x".into()),
            sides_swapped: true,
            can_skip: true,
            files: vec![ConflictSessionFileDto {
                path: "a.txt".into(),
                blocks: 2,
                has_markers: true,
            }],
            ..Default::default()
        };
        let json = serde_json::to_value(&dto).unwrap();
        assert_eq!(json["operation"], "rebase");
        assert_eq!(json["step"]["current"], 3);
        assert_eq!(json["step"]["total"], 7);
        assert_eq!(json["commitSummary"], "feat: x");
        assert_eq!(json["sidesSwapped"], true);
        assert_eq!(json["canSkip"], true);
        assert_eq!(json["files"][0]["hasMarkers"], true);
        assert!(json.get("ours").is_none());
        let back: ConflictSessionDto = serde_json::from_value(json).unwrap();
        assert_eq!(back, dto);
        assert_eq!(VcConflictSession::TYPE, "vc.conflictSession");
        assert_eq!(VcConflictResultDiff::TYPE, "vc.conflictResultDiff");
    }

    #[test]
    fn f_25_reflog_y_deshacer_serializan_en_camel_case() {
        let q: VcReflog = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert_eq!(q.reference, None);
        assert_eq!(
            serde_json::to_string(&VcReflog {
                repo: "/r".into(),
                reference: Some("main".into()),
                limit: None,
            })
            .unwrap(),
            r#"{"repo":"/r","ref":"main"}"#
        );
        let undo = UndoLastOperation {
            repo: "/r".into(),
            entry_id: 3,
        };
        assert_eq!(
            serde_json::to_string(&undo).unwrap(),
            r#"{"repo":"/r","entryId":3}"#
        );
        let plan = UndoPlanDto {
            action: Some(UndoActionDto::ResetKeep),
            blocked: Some(UndoBlockDto::HeadMoved),
            warnings: vec![UndoWarningDto::DirtyTree],
            ..Default::default()
        };
        let json = serde_json::to_value(&plan).unwrap();
        assert_eq!(json["action"], "reset-keep");
        assert_eq!(json["blocked"], "head-moved");
        assert_eq!(json["warnings"][0], "dirty-tree");
        assert_eq!(
            serde_json::to_value(JournalOperationDto::DeleteBranch).unwrap(),
            "delete-branch"
        );
        assert_eq!(
            serde_json::to_value(ReflogActionDto::CherryPick).unwrap(),
            "cherry-pick"
        );
    }

    #[test]
    fn f_30_comparar_refs_serializa_en_camel_case() {
        let q: VcCompareRefs =
            serde_json::from_str(r#"{"repo":"/r","base":"main","compared":"feature/x"}"#).unwrap();
        assert_eq!(q.compared, "feature/x");
        assert_eq!(VcCompareRefs::TYPE, "vc.compareRefs");
        assert_eq!(VcCompareFileDiff::TYPE, "vc.compareFileDiff");
        let dto = RefsComparisonDto {
            base: "main".into(),
            compared: "feature/x".into(),
            base_hash: "a".into(),
            compared_hash: "b".into(),
            merge_base: Some("c".into()),
            ahead: 2,
            behind: 1,
            state: CompareStateDto::FastForward,
            ahead_commits: vec![],
            behind_commits: vec![],
            files: vec![],
            base_paths: vec!["src/a.rs".into()],
            truncated: false,
        };
        let json = serde_json::to_value(&dto).unwrap();
        assert_eq!(json["state"], "fast-forward");
        assert_eq!(json["mergeBase"], "c");
        assert_eq!(json["basePaths"][0], "src/a.rs");
        assert_eq!(json["aheadCommits"], serde_json::json!([]));
        assert_eq!(
            serde_json::to_value(CompareStateDto::Diverged).unwrap(),
            "diverged"
        );
        let commit = CompareCommitDto {
            hash: "h".into(),
            short_hash: "h".into(),
            summary: "s".into(),
            author_name: "Ana".into(),
            author_email: "ana@x".into(),
            date: "2026-01-01T00:00:00+00:00".into(),
            files: vec!["a.rs".into()],
        };
        assert_eq!(serde_json::to_value(&commit).unwrap()["authorName"], "Ana");
    }

    #[test]
    fn f_25_diff_perdidos_y_limpieza_serializan_en_camel_case() {
        let q: VcRefDiff = serde_json::from_str(r#"{"repo":"/r","target":"abc"}"#).unwrap();
        assert!(!q.own_changes);
        let q: VcRefDiff =
            serde_json::from_str(r#"{"repo":"/r","target":"abc","ownChanges":true}"#).unwrap();
        assert!(q.own_changes);
        let lost = LostCommitDto {
            hash: "abcdef0".into(),
            short_hash: "abcdef0".into(),
            summary: "wip".into(),
            author_name: "Ana".into(),
            date: "2026-12-08T10:00:00+01:00".into(),
        };
        assert_eq!(serde_json::to_value(&lost).unwrap()["shortHash"], "abcdef0");
        let e: ExpireReflog =
            serde_json::from_str(r#"{"repo":"/r","days":30,"confirm":"r"}"#).unwrap();
        assert_eq!(e.days, 30);
        assert_eq!(ExpireReflog::TYPE, "vc.reflog.expire");
    }

    #[test]
    fn f_27_ignorar_serializa_en_camel_case() {
        let preview = IgnorePreviewDto {
            pattern: "*.log".into(),
            file: ".git/info/exclude".into(),
            already_present: false,
            tracked: true,
            affected: "logs/a.log".into(),
            ignored_by: Some(IgnoreRuleDto {
                file: "web/.gitignore".into(),
                line: 3,
                pattern: "*.log".into(),
            }),
        };
        let json = serde_json::to_value(&preview).unwrap();
        assert_eq!(json["alreadyPresent"], false);
        assert_eq!(json["tracked"], true);
        assert_eq!(json["ignoredBy"]["file"], "web/.gitignore");
        let folder: IgnoreTargetDto = serde_json::from_str(r#""folder-gitignore""#).unwrap();
        assert_eq!(folder, IgnoreTargetDto::FolderGitignore);
        let rule = RulePreviewDto {
            line: 2,
            pattern: "dist/".into(),
            negated: false,
            matches: vec!["dist/app.js".into()],
            more: true,
        };
        assert_eq!(serde_json::to_value(&rule).unwrap()["more"], true);
        let untrack: UntrackPaths =
            serde_json::from_str(r#"{"repo":"/r","paths":["a","b"]}"#).unwrap();
        assert_eq!(untrack.paths.len(), 2);
        assert_eq!(VcTrackedIgnored::TYPE, "vc.ignore.trackedIgnored");
        let add: IgnorePath = serde_json::from_str(
            r#"{"repo":"/r","path":"a.log","kind":"extension","target":"exclude"}"#,
        )
        .unwrap();
        assert_eq!(add.kind, IgnoreKindDto::Extension);
        assert_eq!(add.target, IgnoreTargetDto::Exclude);
        assert!(!add.untrack);
    }

    #[test]
    fn f_29_hooks_serializan_en_camel_case_y_el_error_es_compatible() {
        // Un error sin hook (versión anterior o error normal) sigue siendo válido y no lo serializa.
        let e: ErrorDto = serde_json::from_str(r#"{"code":"git.failed","message":"x"}"#).unwrap();
        assert!(e.hook.is_none());
        assert!(serde_json::to_value(&e).unwrap().get("hook").is_none());
        let e = ErrorDto {
            code: "git.hook-failed".into(),
            message: "pre-commit".into(),
            hook: Some(Box::new(HookFailureDto {
                hook: "pre-commit".into(),
                exit_code: 1,
                stdout: String::new(),
                stderr: "lint".into(),
                duration_ms: 12,
            })),
        };
        let json = serde_json::to_value(&e).unwrap();
        assert_eq!(json["hook"]["exitCode"], 1);
        assert_eq!(json["hook"]["durationMs"], 12);
        let hook = HookDto {
            name: "pre-commit".into(),
            path: "/r/.git/hooks/pre-commit".into(),
            active: true,
            executable: false,
            manager: Some(HookManagerDto::PreCommit),
            last_run: None,
        };
        let json = serde_json::to_value(&hook).unwrap();
        assert_eq!(json["manager"], "pre-commit");
        assert!(json.get("lastRun").is_none());
        let hooks: HooksDto =
            serde_json::from_str(r#"{"dir":"/r/.git/hooks","hooks":[]}"#).unwrap();
        assert!(!hooks.git_hook_run && hooks.hooks_path.is_none() && hooks.managers.is_empty());
        let run: RunHook = serde_json::from_str(r#"{"repo":"/r","name":"commit-msg"}"#).unwrap();
        assert!(run.message.is_none());
        let out = HookRunDto {
            hook: "commit-msg".into(),
            exit_code: 0,
            stdout: "ok".into(),
            stderr: String::new(),
            duration_ms: 5,
            via_git: true,
            at: "2026-12-08T10:00:00Z".into(),
        };
        assert_eq!(serde_json::to_value(&out).unwrap()["viaGit"], true);
    }

    #[test]
    fn f_25_7_y_f_25_8_caducidad_y_recuperar_estado_en_camel_case() {
        let rule = ReflogExpiryRuleDto {
            value: "90.days".into(),
            days: Some(90),
            never: false,
            is_default: true,
        };
        let json = serde_json::to_value(&rule).unwrap();
        assert_eq!(json["isDefault"], true);
        assert_eq!(json["days"], 90);
        let msg: RecoverState = serde_json::from_str(
            r#"{"repo":"/r","target":"abc","kind":"hard","backupBranch":"respaldo/x"}"#,
        )
        .unwrap();
        assert_eq!(msg.kind, ResetKindDto::Hard);
        assert_eq!(msg.backup_branch.as_deref(), Some("respaldo/x"));
        let no_backup: RecoverState =
            serde_json::from_str(r#"{"repo":"/r","target":"abc","kind":"soft"}"#).unwrap();
        assert!(no_backup.backup_branch.is_none());
        let preview = RecoverPreviewDto {
            same_as_head: true,
            suggested_backup: "respaldo/main".into(),
            ..Default::default()
        };
        let json = serde_json::to_value(&preview).unwrap();
        assert_eq!(json["sameAsHead"], true);
        assert_eq!(json["suggestedBackup"], "respaldo/main");
        assert_eq!(RecoverState::TYPE, "vc.recoverState");
        assert_eq!(VcReflogExpiry::TYPE, "vc.reflog.expiry");
    }

    #[test]
    fn f_26_12_a_f_26_15_objetos_acciones_y_clon_sin_lfs() {
        let pull: LfsPull = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert_eq!(pull.include, None);
        let fetch: LfsFetch = serde_json::from_str(r#"{"repo":"/r","include":"a.psd"}"#).unwrap();
        assert_eq!(fetch.include.as_deref(), Some("a.psd"));
        assert_eq!(LfsFetch::TYPE, "vc.lfs.fetch");
        assert_eq!(VcLfsFsck::TYPE, "vc.lfs.fsck");
        let fsck = LfsFsckDto {
            ok: false,
            issues: vec![LfsFsckIssueDto {
                scope: "objects".into(),
                kind: "corruptObject".into(),
                detail: "a.bin".into(),
            }],
            output: String::new(),
        };
        assert_eq!(
            serde_json::to_value(&fsck).unwrap()["issues"][0]["kind"],
            "corruptObject"
        );
        let status = LfsStatusDto {
            hooks_installed: true,
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_value(&status).unwrap()["hooksInstalled"],
            true
        );
        let clone: CloneRepository = serde_json::from_str(
            r#"{"url":"u","parentDir":"/p","directoryName":"d","skipLfs":true}"#,
        )
        .unwrap();
        assert!(clone.skip_lfs);
        let old: CloneRepository =
            serde_json::from_str(r#"{"url":"u","parentDir":"/p","directoryName":"d"}"#).unwrap();
        assert!(!old.skip_lfs);
    }

    #[test]
    fn f_26_9_a_f_26_11_lfs_y_archivos_grandes_en_camel_case() {
        let file: LfsFileDto =
            serde_json::from_str(r#"{"path":"a.psd","oid":"x","downloaded":true}"#).unwrap();
        assert_eq!(file.size, None);
        let status = LfsStatusDto {
            total_bytes: 10,
            breakdown: vec![LfsBreakdownDto {
                category: LfsCategoryDto::Images,
                files: 1,
                bytes: 10,
            }],
            ..Default::default()
        };
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["totalBytes"], 10);
        assert_eq!(json["breakdown"][0]["category"], "images");
        let q: VcLargeFiles = serde_json::from_str(r#"{"repo":"/r","thresholdMb":5}"#).unwrap();
        assert_eq!(q.threshold_mb, Some(5));
        let c: ConfigureLfs = serde_json::from_str(r#"{"repo":"/r","track":["*.psd"]}"#).unwrap();
        assert!(!c.install && c.untrack.is_empty());
        let p = LfsTrackPreviewDto {
            lfs_installed: true,
            ..Default::default()
        };
        assert_eq!(serde_json::to_value(&p).unwrap()["lfsInstalled"], true);
    }

    #[test]
    fn f_26_submodulos_y_lfs_serializan_en_camel_case() {
        let sub = SubmoduleDto {
            name: "vendor/lib".into(),
            path: "vendor/lib".into(),
            url: None,
            expected_commit: Some("abc".into()),
            current_commit: None,
            state: SubmoduleStateDto::CommitDiffers,
            branch: Some("main".into()),
            ahead: Some(0),
            behind: Some(3),
            depth: 1,
            dirty: true,
        };
        let json = serde_json::to_value(&sub).unwrap();
        assert_eq!(json["dirty"], true);
        assert_eq!(json["state"], "commit-differs");
        assert_eq!(json["expectedCommit"], "abc");
        assert_eq!(json["behind"], 3);
        assert_eq!(json["depth"], 1);
        assert!(json.get("url").is_none());
        // Un submódulo de la versión anterior (sin rama ni ahead/behind) sigue siendo válido.
        let old: SubmoduleDto =
            serde_json::from_str(r#"{"name":"a","path":"a","state":"up-to-date"}"#).unwrap();
        assert_eq!((old.branch, old.ahead, old.depth), (None, None, 0));
        let rm: RemoveSubmodule = serde_json::from_str(
            r#"{"repo":"/r","path":"vendor/lib","keepFiles":true,"confirm":"vendor/lib"}"#,
        )
        .unwrap();
        assert!(rm.keep_files && !rm.keep_gitmodules);
        let preview = SubmoduleRemotePreviewDto {
            upstream: "origin/main".into(),
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_value(&preview).unwrap()["upstream"],
            "origin/main"
        );
        let lfs: LfsStatusDto =
            serde_json::from_str(r#"{"usesLfs":true,"installed":false}"#).unwrap();
        assert!(lfs.uses_lfs && lfs.files.is_empty());
        // Un `StatusDto` sin submódulos (versión anterior) sigue siendo válido.
        let status: StatusDto = serde_json::from_str(
            r#"{"branch":"main","detached":false,"head":null,"upstream":null,"ahead":0,"behind":0,
                "staged":[],"unstaged":[],"conflicted":[],"operation":null,"canCommit":false}"#,
        )
        .unwrap();
        assert!(status.submodules.is_empty());
    }

    #[test]
    fn f_24_1_la_autenticacion_ssh_se_serializa_etiquetada_y_sin_secretos() {
        let input = SshConnectionInputDto {
            name: "dev".into(),
            host: "dev.example.com".into(),
            port: Some(2222),
            user: Some("ana".into()),
            auth: SshAuthDto::Key {
                path: "~/.ssh/id_ed25519".into(),
            },
        };
        let json = serde_json::to_value(&input).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "name": "dev",
                "host": "dev.example.com",
                "port": 2222,
                "user": "ana",
                "auth": { "kind": "key", "path": "~/.ssh/id_ed25519" }
            })
        );
        let agent: SshAuthDto =
            serde_json::from_value(serde_json::json!({ "kind": "agent" })).unwrap();
        assert_eq!(agent, SshAuthDto::Agent);
        let config: SshAuthDto =
            serde_json::from_value(serde_json::json!({ "kind": "config" })).unwrap();
        assert_eq!(config, SshAuthDto::Config);
    }

    #[test]
    fn f_15_la_auditoria_serializa_en_camel_case() {
        let entry = AuditEntryDto {
            id: 7,
            at: "2026-12-05T10:00:00.000Z".into(),
            origin: AuditOriginDto::Gh,
            command: "gh".into(),
            args: vec!["pr".into(), "list".into()],
            cwd: Some("/repos/arka".into()),
            duration_ms: 120,
            code: 0,
            summary: "42 feat: login".into(),
            output: "42 feat: login".into(),
            output_truncated: false,
        };
        let json = serde_json::to_value(&entry).unwrap();
        assert_eq!(json["durationMs"], 120);
        assert_eq!(json["outputTruncated"], false);
        assert_eq!(json["origin"], "gh");
        assert_eq!(
            serde_json::to_string(&AuditLogEntries::default()).unwrap(),
            "{}"
        );
    }

    #[test]
    fn el_filtro_vacio_se_serializa_compacto() {
        assert_eq!(
            serde_json::to_string(&HistoryFilterDto::default()).unwrap(),
            r#"{"merges":"all"}"#
        );
    }

    #[test]
    fn f_02_3_las_queries_de_commit_aceptan_un_padre_opcional() {
        let sin_padre: VcCommitDetail =
            serde_json::from_str(r#"{"repo":"/r","hash":"abc"}"#).unwrap();
        assert_eq!(sin_padre.parent, None);
        let con_padre: VcCommitDetail =
            serde_json::from_str(r#"{"repo":"/r","hash":"abc","parent":"def"}"#).unwrap();
        assert_eq!(con_padre.parent.as_deref(), Some("def"));
        let diff: VcCommitFileDiff =
            serde_json::from_str(r#"{"repo":"/r","hash":"abc","path":"a.rs"}"#).unwrap();
        assert_eq!(diff.parent, None);
        assert_eq!(
            serde_json::to_string(&diff).unwrap(),
            r#"{"repo":"/r","hash":"abc","path":"a.rs"}"#
        );
    }

    #[test]
    fn los_worktrees_serializan_en_camel_case() {
        let wt = WorktreeDto {
            path: "/r/wt".into(),
            head: "abc".into(),
            branch: Some("feature/x".into()),
            is_main: false,
            is_locked: true,
            lock_reason: Some("en uso".into()),
            is_prunable: false,
            prunable_reason: None,
            is_detached: false,
            dirty_count: 2,
            status_unknown: false,
            is_offline: true,
            color: 3,
            color_persisted: true,
        };
        let json = serde_json::to_string(&wt).unwrap();
        assert!(json.contains(r#""isMain":false"#), "{json}");
        assert!(json.contains(r#""lockReason":"en uso""#), "{json}");
        assert!(json.contains(r#""dirtyCount":2"#), "{json}");
        assert!(json.contains(r#""isOffline":true"#), "{json}");
        assert!(json.contains(r#""color":3"#), "{json}");
        assert!(json.contains(r#""colorPersisted":true"#), "{json}");
        let volume = VolumeDto {
            name: "Externo".into(),
            mount_point: "/Volumes/Externo".into(),
            total_bytes: 2_000_000_000_000,
            available_bytes: 4_000_000_000,
            is_low_space: true,
        };
        let volume_json = serde_json::to_string(&volume).unwrap();
        assert!(volume_json.contains(r#""mountPoint":"/Volumes/Externo""#));
        assert!(volume_json.contains(r#""availableBytes":4000000000"#));
        let location: WorktreeLocationDto =
            serde_json::from_str(r#"{"repoBase":"/Volumes/X","effectiveBase":"/Volumes/X"}"#)
                .unwrap();
        assert_eq!(location.global_base, None);
        assert_eq!(location.repo_base.as_deref(), Some("/Volumes/X"));
        let set: SetWorktreeRepoBase =
            serde_json::from_str(r#"{"repo":"/r","baseDir":"/Volumes/X"}"#).unwrap();
        assert_eq!(set.base_dir.as_deref(), Some("/Volumes/X"));
        let v: VcValidateWorktreeCreate =
            serde_json::from_str(r#"{"repo":"/r","branch":"x","path":"/p","createBranch":true}"#)
                .unwrap();
        assert!(v.create_branch && v.from.is_none());
        assert_eq!(
            serde_json::to_string(&WorktreePathStateDto::Occupied).unwrap(),
            r#""occupied""#
        );
        let set: SetWorktreeColor =
            serde_json::from_str(r#"{"repo":"/r","path":"/r/wt","color":9}"#).unwrap();
        assert_eq!(set.color, 9);
        let ensure: EnsureWorktreeColors = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert_eq!(ensure.repo, "/r");
    }

    #[test]
    fn f_157_las_columnas_del_historial_son_compatibles_y_se_acotan() {
        let defaults = GraphColumnsDto::default();
        assert_eq!(defaults.author_width, 120);
        assert!(defaults.show_graph && defaults.show_refs && defaults.show_badges);
        let legacy: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert_eq!(legacy.graph_columns, GraphColumnsDto::default());
        let custom = GraphColumnsDto {
            author_width: 5,
            date_width: 999,
            hash_width: 0,
            graph_width: 999,
            author_mode: GraphAuthorModeDto::AvatarOnly,
            show_date: false,
            ..Default::default()
        }
        .sanitized();
        assert_eq!(
            (custom.author_width, custom.date_width, custom.hash_width),
            (48, 240, 48)
        );
        assert_eq!(custom.graph_width, 600);
        assert_eq!(custom.author_mode, GraphAuthorModeDto::AvatarOnly);
        assert!(!custom.show_date);
        let json = serde_json::to_value(&defaults).unwrap();
        assert_eq!(json["authorMode"], serde_json::json!("avatarName"));
    }

    #[test]
    fn f_02_7_el_tamano_del_grafo_es_compatible_y_acotado() {
        let old: GraphColumnsDto = serde_json::from_str(r#"{"authorWidth":100}"#).unwrap();
        assert_eq!(old.graph_scale, 100);
        assert_eq!(GraphColumnsDto::default().graph_scale, 100);
        let tiny = GraphColumnsDto {
            graph_scale: 10,
            ..Default::default()
        };
        assert_eq!(tiny.sanitized().graph_scale, GRAPH_SCALE_MIN);
        let huge = GraphColumnsDto {
            graph_scale: 900,
            ..Default::default()
        };
        assert_eq!(huge.sanitized().graph_scale, GRAPH_SCALE_MAX);
        let json = serde_json::to_value(GraphColumnsDto::default()).unwrap();
        assert_eq!(json["graphScale"], serde_json::json!(100));
    }

    #[test]
    fn f_02_5_la_columna_rama_tag_es_compatible_y_acotada() {
        let old: GraphColumnsDto = serde_json::from_str(r#"{"authorWidth":100}"#).unwrap();
        assert_eq!(old.refs_width, 170);
        let narrow = GraphColumnsDto {
            refs_width: 5,
            ..Default::default()
        };
        assert_eq!(narrow.sanitized().refs_width, 80);
        let wide = GraphColumnsDto {
            refs_width: 9_999,
            ..Default::default()
        };
        assert_eq!(wide.sanitized().refs_width, 360);
    }

    #[test]
    fn f_02_5_los_ajustes_del_grafo_inmersivo_son_compatibles() {
        let defaults = GraphFocusSettingsDto::default();
        assert_eq!(defaults.layout, GraphLayoutModeDto::Metro);
        assert_eq!(defaults.focus, GraphFocusModeDto::Dimmed);
        assert_eq!(defaults.labels, GraphLabelDensityDto::Full);
        assert!(defaults.avatars && defaults.minimap);
        let legacy: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert_eq!(legacy.graph_focus, GraphFocusSettingsDto::default());
        let partial: GraphFocusSettingsDto =
            serde_json::from_str(r#"{"focus":"hide","labels":"compact"}"#).unwrap();
        assert_eq!(partial.focus, GraphFocusModeDto::Hide);
        assert_eq!(partial.labels, GraphLabelDensityDto::Compact);
        assert!(partial.avatars && partial.minimap);
        let json = serde_json::to_value(GraphFocusSettingsDto {
            layout: GraphLayoutModeDto::Topological,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(json["layout"], serde_json::json!("topological"));
        let patch: SettingsPatch =
            serde_json::from_str(r#"{"graphFocus":{"minimap":false}}"#).unwrap();
        assert!(!patch.graph_focus.unwrap().minimap);
        assert_eq!(
            serde_json::to_string(&SettingsPatch::default()).unwrap(),
            "{}"
        );
    }

    #[test]
    fn f_31_ajustes_de_firmas_activados_por_defecto_y_compatibles() {
        let d = AppSettingsDto::default();
        assert!(d.signature_badges);
        assert_eq!(d.gnupg_home, None);
        let legacy: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert!(legacy.signature_badges);
        let patch: SettingsPatch =
            serde_json::from_str(r#"{"signatureBadges":false,"gnupgHome":null}"#).unwrap();
        assert_eq!(patch.signature_badges, Some(false));
        assert_eq!(patch.gnupg_home, Some(None));
        let set: SettingsPatch = serde_json::from_str(r#"{"gnupgHome":"/k"}"#).unwrap();
        assert_eq!(set.gnupg_home, Some(Some("/k".into())));
    }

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

    #[test]
    fn f_28_las_notificaciones_vienen_activadas_y_son_compatibles() {
        assert!(AppSettingsDto::default().notifications_enabled);
        let json = serde_json::to_value(AppSettingsDto::default()).unwrap();
        assert_eq!(json["notificationsEnabled"], serde_json::json!(true));
        let legacy: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert!(legacy.notifications_enabled);
        let off: SettingsPatch = serde_json::from_str(r#"{"notificationsEnabled":false}"#).unwrap();
        assert_eq!(off.notifications_enabled, Some(false));
        let notify = serde_json::to_value(NotifySystem {
            title: "Arka".into(),
            body: "Clonado".into(),
        })
        .unwrap();
        assert_eq!(notify, serde_json::json!({"title":"Arka","body":"Clonado"}));
    }

    #[test]
    fn f_169_gravatar_viene_activado_por_defecto_y_respeta_el_false_explicito() {
        assert!(
            AppSettingsDto::default().gravatar_enabled,
            "una instalación nueva arranca con Gravatar activado"
        );
        let json = serde_json::to_value(AppSettingsDto::default()).unwrap();
        assert_eq!(json["gravatarEnabled"], serde_json::json!(true));

        let legacy: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert!(
            legacy.gravatar_enabled,
            "un documento antiguo sin el campo también carga Gravatar activado"
        );

        let disabled: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge","gravatarEnabled":false}"#,
        )
        .unwrap();
        assert!(
            !disabled.gravatar_enabled,
            "un false explícito del usuario se conserva"
        );
    }

    #[test]
    fn f_18_los_terminales_serializan_en_camel_case_y_los_ajustes_son_compatibles() {
        let opened = TerminalOpenedDto {
            id: "t1".into(),
            title: "feature/login · zsh".into(),
        };
        assert_eq!(
            serde_json::to_string(&opened).unwrap(),
            r#"{"id":"t1","title":"feature/login · zsh"}"#
        );
        let exit = TerminalExitDto {
            id: "t1".into(),
            code: Some(7),
        };
        assert_eq!(
            serde_json::to_string(&exit).unwrap(),
            r#"{"id":"t1","code":7}"#
        );
        assert_eq!(
            serde_json::to_string(&TerminalExitDto {
                id: "t1".into(),
                code: None
            })
            .unwrap(),
            r#"{"id":"t1"}"#
        );

        // Los ajustes antiguos (sin campos de terminal) siguen cargando.
        let old: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert_eq!(old.terminal_shell, None);
        assert_eq!(old.terminal_app, None);
        assert!(
            old.gravatar_enabled,
            "#169: un documento antiguo sin el campo carga Gravatar activado"
        );
        assert_eq!(
            serde_json::to_string(&AppSettingsDto::default()).unwrap(),
            r#"{"theme":"dark","language":"es","gitPath":"git","ghPath":"gh","pullMode":"merge","worktreesBaseDir":null,"autoRefreshMinutes":10,"autoFetchMinutes":5,"gravatarEnabled":true,"graphColumns":{"graphWidth":0,"authorWidth":120,"dateWidth":96,"hashWidth":60,"refsWidth":170,"showGraph":true,"authorMode":"avatarName","showDate":true,"relativeDate":true,"showHash":true,"showRefs":true,"showBadges":true,"graphScale":100},"graphFocus":{"layout":"metro","focus":"dimmed","labels":"full","avatars":true,"minimap":true},"notificationsEnabled":true,"signatureBadges":true,"checkUpdatesOnStart":true,"closeBehavior":"background","launchAtLogin":false}"#
        );

        let patch: SettingsPatch =
            serde_json::from_str(r#"{"terminalShell":"/bin/fish","terminalApp":"iTerm"}"#).unwrap();
        assert_eq!(patch.terminal_shell, Some(Some("/bin/fish".into())));
        assert_eq!(patch.terminal_app, Some(Some("iTerm".into())));
        let clear = SettingsPatch {
            terminal_shell: Some(None),
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_string(&clear).unwrap(),
            r#"{"terminalShell":null}"#,
            "el patch debe poder volver al valor por defecto"
        );
        // `null` debe llegar como «vaciar» (Some(None)), no confundirse con un campo ausente.
        let clear: SettingsPatch = serde_json::from_str(r#"{"terminalShell":null}"#).unwrap();
        assert_eq!(clear.terminal_shell, Some(None));
        assert_eq!(clear.terminal_app, None);
        let clear: SettingsPatch = serde_json::from_str(r#"{"terminalApp":null}"#).unwrap();
        assert_eq!(clear.terminal_app, Some(None));
        let clear: SettingsPatch = serde_json::from_str(r#"{"worktreesBaseDir":null}"#).unwrap();
        assert_eq!(clear.worktrees_base_dir, Some(None));
        let absent: SettingsPatch = serde_json::from_str("{}").unwrap();
        assert_eq!(absent.terminal_shell, None);
        assert_eq!(absent.worktrees_base_dir, None);
        assert_eq!(absent.gravatar_enabled, None);
        // #90: el ajuste de Gravatar viaja en camelCase; #169 lo activa por defecto.
        let gravatar: SettingsPatch = serde_json::from_str(r#"{"gravatarEnabled":true}"#).unwrap();
        assert_eq!(gravatar.gravatar_enabled, Some(true));
        assert_eq!(
            serde_json::to_string(&SettingsPatch {
                gravatar_enabled: Some(true),
                ..Default::default()
            })
            .unwrap(),
            r#"{"gravatarEnabled":true}"#
        );
        let configured = AppSettingsDto {
            terminal_shell: Some("/bin/fish".into()),
            terminal_app: Some("iTerm".into()),
            ..Default::default()
        };
        let json = serde_json::to_string(&configured).unwrap();
        assert!(json.contains(r#""terminalShell":"/bin/fish""#), "{json}");
        assert!(json.contains(r#""terminalApp":"iTerm""#), "{json}");
        let cmd: OpenSystemTerminal = serde_json::from_str(r#"{"cwd":"/r/wt"}"#).unwrap();
        assert_eq!(cmd.cwd, "/r/wt");
    }

    #[test]
    fn el_tamano_del_repo_usa_camel_case_y_omite_el_ahorro_sin_baseline() {
        let size = RepoSizeDto {
            loose_objects: 3,
            packed_objects: 40,
            packs: 2,
            loose_size_bytes: 4096,
            pack_size_bytes: 8192,
            prune_packable: 1,
            garbage_objects: 0,
            garbage_size_bytes: 0,
            total_bytes: 12288,
            saved_bytes: None,
            saved_percent: None,
        };
        assert_eq!(
            serde_json::to_string(&size).unwrap(),
            r#"{"looseObjects":3,"packedObjects":40,"packs":2,"looseSizeBytes":4096,"packSizeBytes":8192,"prunePackable":1,"garbageObjects":0,"garbageSizeBytes":0,"totalBytes":12288}"#
        );
        let q: VcRepoSize = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert_eq!(q.baseline_bytes, None);
        let q: VcRepoSize = serde_json::from_str(r#"{"repo":"/r","baselineBytes":12288}"#).unwrap();
        assert_eq!(q.baseline_bytes, Some(12288));
    }

    #[test]
    fn f_17_2_historico_de_tamano_serializa_en_camel_case() {
        let sample = RepoSizeSampleDto {
            day: "2026-12-08".into(),
            total_bytes: 6_600_000,
            loose_bytes: 1_700_000,
            pack_bytes: 4_900_000,
        };
        let json = serde_json::to_string(&sample).unwrap();
        assert!(json.contains(r#""totalBytes":6600000"#), "{json}");
        assert!(json.contains(r#""looseBytes""#), "{json}");
        assert!(json.contains(r#""packBytes""#), "{json}");
        let q: VcRepoSizeHistory = serde_json::from_str(r#"{"repo":"/r","days":7}"#).unwrap();
        assert_eq!(q.days, 7);
        assert_eq!(VcRepoSizeHistory::TYPE, "vc.repoSizeHistory");
        assert_eq!(RecordRepoSizeSample::TYPE, "vc.repoSizeSample.record");
        assert_eq!(RecordRepoSizeSample::KIND, MessageKind::Command);
    }

    #[test]
    fn f_17_2_f_17_4_salud_fsck_y_mantenimiento_serializan_en_camel_case() {
        let health = RepoHealthDto {
            size: RepoSizeDto::default(),
            remotes: vec!["origin".into()],
            stale_remote_branches: vec![StaleRemoteBranchDto {
                remote: "origin".into(),
                full_name: "origin/vieja".into(),
                branch: "vieja".into(),
            }],
            orphan_worktrees: vec![PrunableWorktreeDto {
                path: "/repo-viejo".into(),
                reason: Some("gitdir no existe".into()),
            }],
        };
        let json = serde_json::to_string(&health).unwrap();
        assert!(json.contains(r#""staleRemoteBranches""#), "{json}");
        assert!(json.contains(r#""orphanWorktrees""#), "{json}");
        assert!(json.contains(r#""fullName":"origin/vieja""#), "{json}");

        let report: FsckReportDto = serde_json::from_str(
            r#"{"ok":false,"dangling":[],"broken":[{"kind":"broken","objectType":"blob","hash":"abc","message":"missing blob abc"}],"warnings":[],"errors":["fatal: corrupto"]}"#,
        )
        .unwrap();
        assert!(!report.ok);
        assert_eq!(report.broken[0].kind, FsckFindingKindDto::Broken);
        assert_eq!(report.broken[0].object_type.as_deref(), Some("blob"));

        let status = MaintenanceStatusDto {
            supported: true,
            enabled: true,
            tasks: vec![MaintenanceTaskDto {
                name: "gc".into(),
                schedule: "hourly".into(),
            }],
        };
        assert!(
            serde_json::to_string(&status)
                .unwrap()
                .contains(r#""tasks""#)
        );

        let prune: PruneRemote =
            serde_json::from_str(r#"{"repo":"/r","remote":"origin"}"#).unwrap();
        assert_eq!(prune.remote, "origin");
        let fsck: VcFsck = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert_eq!(fsck.repo, "/r");
        assert_eq!(
            serde_json::to_string(&RunMaintenance { repo: "/r".into() }).unwrap(),
            r#"{"repo":"/r"}"#
        );
    }

    #[test]
    fn los_campos_usan_camel_case_como_el_contrato_original() {
        let dto = UrlValidationDto {
            valid: true,
            error: None,
            suggested_name: Some("repo".into()),
        };
        assert_eq!(
            serde_json::to_string(&dto).unwrap(),
            r#"{"valid":true,"error":null,"suggestedName":"repo"}"#
        );
        let c: Checkout = serde_json::from_str(r#"{"repo":"/r","ref":"main"}"#).unwrap();
        assert_eq!(c.reference, "main");
    }

    #[test]
    fn f_19_2_los_grupos_y_asignaciones_serializan_en_camel_case() {
        let groups = ProjectGroupsDto {
            groups: vec![ProjectGroupDto {
                id: "g1".into(),
                name: "Trabajo".into(),
            }],
            assignments: vec![ProjectAssignmentDto {
                path: "/repos/app".into(),
                group_id: "g1".into(),
            }],
        };
        assert_eq!(
            serde_json::to_string(&groups).unwrap(),
            r#"{"groups":[{"id":"g1","name":"Trabajo"}],"assignments":[{"path":"/repos/app","groupId":"g1"}]}"#
        );
        let save: SaveProjectGroup = serde_json::from_str(r#"{"name":"OSS"}"#).unwrap();
        assert_eq!(save.id, None);
        let save: SaveProjectGroup =
            serde_json::from_str(r#"{"id":"g1","name":"Trabajo"}"#).unwrap();
        assert_eq!(save.id.as_deref(), Some("g1"));
        let unassign: AssignProjectGroup =
            serde_json::from_str(r#"{"path":"/repos/app","groupId":null}"#).unwrap();
        assert_eq!(unassign.group_id, None);
    }

    #[test]
    fn f_19_5_el_refresco_automatico_es_opcional_y_compatible() {
        let old: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert_eq!(old.auto_refresh_minutes, DEFAULT_AUTO_REFRESH_MINUTES);
        let patch: SettingsPatch = serde_json::from_str(r#"{"autoRefreshMinutes":0}"#).unwrap();
        assert_eq!(patch.auto_refresh_minutes, Some(0));
        let absent: SettingsPatch = serde_json::from_str("{}").unwrap();
        assert_eq!(absent.auto_refresh_minutes, None);
    }

    #[test]
    fn f_08_1_el_autofetch_es_compatible_y_vale_5_por_defecto() {
        let old: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert_eq!(old.auto_fetch_minutes, 5);
        assert_eq!(DEFAULT_AUTO_FETCH_MINUTES, 5);
        assert_eq!(AppSettingsDto::default().auto_fetch_minutes, 5);
        let json = serde_json::to_value(AppSettingsDto::default()).unwrap();
        assert_eq!(json["autoFetchMinutes"], 5);
        let patch: SettingsPatch = serde_json::from_str(r#"{"autoFetchMinutes":0}"#).unwrap();
        assert_eq!(patch.auto_fetch_minutes, Some(0));
        let absent: SettingsPatch = serde_json::from_str("{}").unwrap();
        assert_eq!(absent.auto_fetch_minutes, None);
    }

    #[test]
    fn f_08_1_el_fetch_manual_no_es_desatendido_por_defecto() {
        let manual: Fetch = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert!(!manual.unattended);
        let auto: Fetch = serde_json::from_str(r#"{"repo":"/r","unattended":true}"#).unwrap();
        assert!(auto.unattended);
    }

    #[test]
    fn f_19_6_el_resultado_del_escaneo_usa_camel_case() {
        let result = ScanFolderResultDto {
            root: "/repos".into(),
            depth: 3,
            repositories: vec![ScannedRepositoryDto {
                path: "/repos/app".into(),
                name: "app".into(),
            }],
            truncated: false,
        };
        assert_eq!(
            serde_json::to_string(&result).unwrap(),
            r#"{"root":"/repos","depth":3,"repositories":[{"path":"/repos/app","name":"app"}],"truncated":false}"#
        );
        let scan: ScanWorkspaceFolder =
            serde_json::from_str(r#"{"path":"/repos","depth":2}"#).unwrap();
        assert_eq!((scan.path.as_str(), scan.depth), ("/repos", 2));
        let add: AddWorkspaceRepositories =
            serde_json::from_str(r#"{"paths":["/repos/a","/repos/b"]}"#).unwrap();
        assert_eq!(add.paths.len(), 2);
    }

    #[test]
    fn f_13_los_dtos_de_github_usan_camel_case_y_toleran_campos_ausentes() {
        let status = GhStatusDto {
            installed: true,
            authenticated: true,
            version: Some("2.60.1".into()),
            user: Some("monalisa".into()),
            host: Some("github.com".into()),
            detail: None,
        };
        assert_eq!(
            serde_json::to_string(&status).unwrap(),
            r#"{"installed":true,"authenticated":true,"version":"2.60.1","user":"monalisa","host":"github.com"}"#
        );

        let pr = PullRequestDto {
            number: 42,
            title: "Arregla el login".into(),
            author: "monalisa".into(),
            author_avatar: None,
            author_email: None,
            head_ref: "feature/login".into(),
            base_ref: "main".into(),
            is_draft: false,
            url: "https://github.com/o/r/pull/42".into(),
            labels: vec!["bug".into()],
            reviewers: vec!["hubot".into()],
            review_decision: Some("APPROVED".into()),
            updated_at: "2026-12-05T10:00:00Z".into(),
            checks: PullRequestChecksDto {
                state: "success".into(),
                total: 2,
                passed: 2,
                failed: 0,
                pending: 0,
            },
        };
        let json = serde_json::to_string(&pr).unwrap();
        assert!(json.contains(r#""headRef":"feature/login""#), "{json}");
        assert!(json.contains(r#""isDraft":false"#), "{json}");
        assert!(json.contains(r#""state":"success""#), "{json}");

        let created: GhCreatedDto = serde_json::from_str(r#"{"number":7}"#).unwrap();
        assert_eq!(created.number, 7);
        assert_eq!(created.url, "");
        let checkout: GhCheckoutPullRequest =
            serde_json::from_str(r#"{"repo":"/r","number":42}"#).unwrap();
        assert_eq!(checkout.number, 42);
        let create: GhCreatePullRequest =
            serde_json::from_str(r#"{"repo":"/r","base":"main","head":"f","title":"t"}"#).unwrap();
        assert!(!create.draft && create.body.is_empty());
        let detail = IssueDetailDto {
            issue: IssueDto {
                number: 7,
                title: "Bug".into(),
                author: "hubot".into(),
                author_avatar: None,
                author_email: None,
                url: "https://github.com/o/r/issues/7".into(),
                updated_at: "2026-12-04T10:00:00Z".into(),
                labels: vec!["bug".into()],
                assignees: vec!["monalisa".into()],
            },
            body: "Cuerpo".into(),
        };
        let json = serde_json::to_string(&detail).unwrap();
        assert!(json.contains(r#""body":"Cuerpo""#), "{json}");
        assert!(json.contains(r#""updatedAt":"#), "{json}");
        let branch: GhCreateIssueBranch = serde_json::from_str(
            r#"{"repo":"/r","number":7,"branch":"feature/7-x","base":"develop"}"#,
        )
        .unwrap();
        assert_eq!((branch.number, branch.branch.as_str()), (7, "feature/7-x"));

        let repositories: GhRepositories =
            serde_json::from_str(r#"{"owner":"Arka-Labs","limit":50}"#).unwrap();
        assert_eq!(repositories.owner.as_deref(), Some("Arka-Labs"));
        assert_eq!(repositories.limit, Some(50));
        let remote = RemoteRepositoryDto {
            name: "arka-git".into(),
            name_with_owner: "josAlba/arka-git".into(),
            owner: "josAlba".into(),
            description: Some("Cliente git".into()),
            url: "https://github.com/josAlba/arka-git".into(),
            clone_url: "git@github.com:josAlba/arka-git.git".into(),
            is_private: true,
            updated_at: "2026-12-05T10:00:00Z".into(),
            language: Some("Rust".into()),
        };
        let json = serde_json::to_string(&remote).unwrap();
        assert!(
            json.contains(r#""nameWithOwner":"josAlba/arka-git""#),
            "{json}"
        );
        assert!(
            json.contains(r#""cloneUrl":"git@github.com:josAlba/arka-git.git""#),
            "{json}"
        );
        let create: GhCreateRepository = serde_json::from_str(
            r#"{"name":"demo","private":true,"localPath":"/tmp/demo","push":true}"#,
        )
        .unwrap();
        assert!(create.private && create.push);
        assert_eq!(create.local_path.as_deref(), Some("/tmp/demo"));
        assert!(create.owner.is_empty() && !create.with_readme);
        let owners: Vec<String> = serde_json::from_str(r#"["monalisa","Arka-Labs"]"#).unwrap();
        assert_eq!(owners.len(), 2);

        let notification = GhNotificationDto {
            id: "1".into(),
            reason: "review_requested".into(),
            title: "Arregla el login".into(),
            item_type: "PullRequest".into(),
            url: "https://github.com/o/r/pull/42".into(),
            repository: "o/r".into(),
            unread: true,
            updated_at: "2026-12-05T10:00:00Z".into(),
        };
        let json = serde_json::to_string(&notification).unwrap();
        assert!(json.contains(r#""itemType":"PullRequest""#), "{json}");
        assert!(json.contains(r#""updatedAt":"#), "{json}");
        let all: GhNotifications = serde_json::from_str("{}").unwrap();
        assert!(!all.all);
        let read: GhMarkNotificationRead = serde_json::from_str(r#"{"id":"1"}"#).unwrap();
        assert_eq!(read.id, "1");
        assert_eq!(
            serde_json::to_string(&GhMarkAllNotificationsRead).unwrap(),
            "null"
        );

        // Los ajustes antiguos sin `ghPath` siguen cargando con `gh` del PATH.
        let old: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert_eq!(old.gh_path, DEFAULT_GH_PATH);
        let clear: SettingsPatch = serde_json::from_str(r#"{"ghPath":null}"#).unwrap();
        assert_eq!(clear.gh_path, Some(None));
    }

    #[test]
    fn f_12_7_los_adjuntos_del_chat_serializan_sus_variantes() {
        let branch = ChatAttachmentDto {
            kind: ChatAttachmentKind::Branch,
            reference: Some("main...feature/x".into()),
        };
        assert_eq!(
            serde_json::to_string(&branch).unwrap(),
            r#"{"kind":"branch","ref":"main...feature/x"}"#
        );
        let pr = ChatAttachmentDto {
            kind: ChatAttachmentKind::PullRequest,
            reference: None,
        };
        assert_eq!(
            serde_json::to_string(&pr).unwrap(),
            r#"{"kind":"pullRequest"}"#
        );
        let preview = ChatPreviewDto {
            characters: 4000,
            estimated_tokens: 1000,
            attachments: vec![ChatAttachmentPreviewDto {
                kind: ChatAttachmentKind::Conflicts,
                reference: None,
                label: "Conflictos abiertos".into(),
                characters: 120,
            }],
        };
        let json = serde_json::to_string(&preview).unwrap();
        assert!(json.contains(r#""estimatedTokens":1000"#), "{json}");
        assert!(json.contains(r#""kind":"conflicts""#), "{json}");
    }

    #[test]
    fn f_12_8_y_f_12_10_los_mensajes_de_prompts_e_historial_toleran_campos_ausentes() {
        let save: ChatHistorySave =
            serde_json::from_str(r#"{"repo":"/r","messages":[{"role":"user","content":"hola"}]}"#)
                .unwrap();
        assert!(save.id.is_none() && save.title.is_none() && save.attachments.is_empty());
        let prompt: SaveChatPrompt =
            serde_json::from_str(r#"{"name":"Tests","body":"{{diff}}"}"#).unwrap();
        assert!(prompt.id.is_none());
        let list: ChatHistoryList = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert_eq!(list.repo, "/r");
    }

    #[test]
    fn f_32_generar_clave_nunca_muestra_la_passphrase_en_debug() {
        let msg: GenerateSshKey = serde_json::from_str(
            r#"{"keyType":"ed25519","name":"id_ed25519","comment":"ana@ejemplo.com","passphrase":"s3creta-larga"}"#,
        )
        .unwrap();
        assert_eq!(msg.key_type, SshKeyTypeDto::Ed25519);
        let debug = format!("{msg:?}");
        assert!(!debug.contains("s3creta-larga"));
        assert!(debug.contains("***"));
        assert_eq!(GenerateSshKey::TYPE, "sshKeys.generate");
        assert_eq!(GenerateSshKey::KIND, MessageKind::Command);
    }

    #[test]
    fn f_32_6_cargar_en_el_agente_nunca_muestra_la_passphrase() {
        let msg: AddSshKeyToAgent =
            serde_json::from_str(r#"{"name":"id","passphrase":"s3creta-larga"}"#).unwrap();
        assert!(!format!("{msg:?}").contains("s3creta-larga"));
        // Sin passphrase el mensaje sigue siendo `{"name": …}`.
        let plain: AddSshKeyToAgent = serde_json::from_str(r#"{"name":"id"}"#).unwrap();
        assert_eq!(
            serde_json::to_value(&plain).unwrap(),
            serde_json::json!({"name": "id"})
        );
        assert_eq!(ImportSshKey::TYPE, "sshKeys.import");
        assert_eq!(DeleteSshKey::KIND, MessageKind::Command);
    }

    #[test]
    fn f_32_claves_ssh_serializan_en_camel_case_sin_privada() {
        let key = SshKeyDto {
            name: "id_ed25519".into(),
            public_path: "/home/ana/.ssh/id_ed25519.pub".into(),
            key_type: "ED25519".into(),
            bits: Some(256),
            fingerprint: Some("SHA256:abc".into()),
            loaded: true,
            ..SshKeyDto::default()
        };
        let json = serde_json::to_value(&key).unwrap();
        assert_eq!(json["publicPath"], "/home/ana/.ssh/id_ed25519.pub");
        assert_eq!(json["keyType"], "ED25519");
        assert!(json.get("privatePath").is_none());
        assert_eq!(
            serde_json::to_value(SshKeyTestStatus::HostKeyChanged).unwrap(),
            "host-key-changed"
        );
        let q: TestSshKey = serde_json::from_str(r#"{"forge":"gitlab"}"#).unwrap();
        assert_eq!(q.forge, ForgeKind::Gitlab);
        assert_eq!(q.name, None);
    }

    #[test]
    fn f_33_revision_serializa_en_camel_case_con_estados_estables() {
        let q: ReviewOpen = serde_json::from_str(
            r#"{"repo":"/r","target":{"base":"origin/main","head":"origin/x","pr":12}}"#,
        )
        .unwrap();
        assert_eq!(q.target.pr, Some(12));
        assert_eq!(ReviewOpen::TYPE, "review.open");
        let draft: SaveReviewDraft = serde_json::from_str(
            r#"{"repo":"/r","target":{"base":"main","head":"x"},"path":"a.rs","line":3,"body":"b","commit":"c"}"#,
        )
        .unwrap();
        assert_eq!(draft.side, ReviewSideDto::Right);
        assert_eq!(draft.id, None);
        let comment = ReviewCommentDto {
            id: "d1".into(),
            path: "a.rs".into(),
            line: 3,
            side: ReviewSideDto::Left,
            body: "b".into(),
            commit: "c".into(),
            draft: true,
            author: None,
            url: None,
            created_at: String::new(),
            fix_status: FixStatusDto::PossiblyFixed,
        };
        let json = serde_json::to_value(&comment).unwrap();
        assert_eq!(json["fixStatus"], "possibly-fixed");
        assert_eq!(json["side"], "left");
        assert!(json.get("author").is_none());
        assert_eq!(
            serde_json::to_value(ReviewFileStateDto::Changed).unwrap(),
            "changed"
        );
        assert_eq!(
            serde_json::to_value(ReviewSeverityDto::Warning).unwrap(),
            "warning"
        );
        let target = serde_json::to_value(ReviewTargetDto {
            base: "main".into(),
            head: "x".into(),
            pr: None,
        })
        .unwrap();
        assert!(target.get("pr").is_none());
    }

    #[test]
    fn i_224_el_progreso_del_agente_viaja_como_json_etiquetado() {
        let tool = AgentProgressDto::Tool {
            index: 2,
            tool: "search".into(),
            target: Some("favicon".into()),
        };
        let json = serde_json::to_string(&tool).unwrap();
        assert_eq!(
            json,
            r#"{"phase":"tool","index":2,"tool":"search","target":"favicon"}"#
        );
        assert_eq!(
            serde_json::from_str::<AgentProgressDto>(&json).unwrap(),
            tool
        );
        let thinking = serde_json::to_string(&AgentProgressDto::Thinking { index: 0 }).unwrap();
        assert_eq!(thinking, r#"{"phase":"thinking","index":0}"#);
        let done: AgentProgressDto = serde_json::from_str(
            r#"{"phase":"done","index":1,"step":{"tool":"read_file","detail":"x","confidence":"EXTRACTED","status":"error"}}"#,
        )
        .unwrap();
        match done {
            AgentProgressDto::Done { step, .. } => {
                assert_eq!(step.status, AgentStepStatusDto::Error)
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn i_225_pasos_y_mensajes_antiguos_siguen_siendo_validos() {
        let step: AgentStepDto =
            serde_json::from_str(r#"{"tool":"search","detail":"x","confidence":"EXTRACTED"}"#)
                .unwrap();
        assert_eq!(step.status, AgentStepStatusDto::Ok);
        assert_eq!(step.target, None);
        let msg: ChatMessageDto =
            serde_json::from_str(r#"{"role":"assistant","content":"hola"}"#).unwrap();
        assert!(msg.steps.is_empty());
        let json = serde_json::to_string(&msg).unwrap();
        assert!(!json.contains("steps"), "{json}");
    }

    #[test]
    fn f_35_bisect_serializa_en_camel_case() {
        assert_eq!(VcBisectState::TYPE, "vc.bisectState");
        assert_eq!(StartBisect::TYPE, "vc.bisectStart");
        let mark: MarkBisect = serde_json::from_str(r#"{"repo":"/r","verdict":"skip"}"#).unwrap();
        assert_eq!(mark.verdict, BisectVerdictDto::Skip);
        let state = BisectStateDto {
            active: true,
            original_head: Some("main".into()),
            remaining: 3,
            steps: 2,
            possible_first_bad: vec!["h".into()],
            ..Default::default()
        };
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json["originalHead"], "main");
        assert_eq!(json["possibleFirstBad"][0], "h");
        assert!(json.get("firstBad").is_none());
        let check = BisectCheckDto {
            good_hash: "g".into(),
            bad_hash: "b".into(),
            good_is_ancestor: true,
            candidates: 5,
            steps: 3,
        };
        assert_eq!(
            serde_json::to_value(&check).unwrap()["goodIsAncestor"],
            true
        );
    }

    #[test]
    fn f_38_archivar_y_notas_serializan_en_camel_case() {
        let cmd: ArchiveRef = serde_json::from_str(
            r#"{"repo":"/r","reference":"main","format":"tar-gz","directory":"/tmp","fileName":"a.tar.gz"}"#,
        )
        .unwrap();
        assert_eq!(cmd.format, ArchiveFormatDto::TarGz);
        assert!(cmd.prefix.is_empty() && cmd.excludes.is_empty() && !cmd.overwrite);
        assert_eq!(serde_json::to_value(ArchiveFormatDto::Zip).unwrap(), "zip");
        let out = ArchiveResultDto {
            path: "/tmp/a.zip".into(),
            size_bytes: 42,
        };
        assert_eq!(serde_json::to_value(&out).unwrap()["sizeBytes"], 42);
        assert_eq!(ArchiveRef::KIND, MessageKind::Command);
        assert_eq!(VcCommitNote::KIND, MessageKind::Query);
        assert_eq!(VcNotes::TYPE, "vc.notes.list");
        assert_eq!(PushNotes::KIND, MessageKind::Command);
        let note = CommitNoteDto {
            hash: "h".into(),
            short_hash: "h".into(),
            summary: "s".into(),
            author_name: "Ana".into(),
            date: "2026-01-01T00:00:00+00:00".into(),
            note: "revisado".into(),
        };
        let json = serde_json::to_value(&note).unwrap();
        assert_eq!(json["shortHash"], "h");
        assert_eq!(json["authorName"], "Ana");
    }

    #[test]
    fn f_36_parches_serializan_en_camel_case() {
        let export: VcExportPatches = serde_json::from_str(
            r#"{"repo":"/r","range":{"kind":"range","from":"main","to":"feature/x"},"outDir":"/tmp/p","singleFile":true,"fileName":"x.patch"}"#,
        )
        .unwrap();
        assert_eq!(
            export.range,
            PatchRangeDto::Range {
                from: "main".into(),
                to: "feature/x".into()
            }
        );
        assert!(export.single_file);
        let commit: PatchRangeDto =
            serde_json::from_str(r#"{"kind":"commit","rev":"abc1234"}"#).unwrap();
        assert_eq!(
            commit,
            PatchRangeDto::Commit {
                rev: "abc1234".into()
            }
        );
        let source: PatchSourceDto =
            serde_json::from_str(r#"{"kind":"text","content":"diff --git"}"#).unwrap();
        assert_eq!(
            source,
            PatchSourceDto::Text {
                content: "diff --git".into()
            }
        );
        let apply: VcApplyPatch = serde_json::from_str(
            r#"{"repo":"/r","source":{"kind":"files","paths":["/a.patch"]},"mode":"am"}"#,
        )
        .unwrap();
        assert_eq!(apply.mode, PatchApplyModeDto::Am);
        let preview = PatchPreviewDto {
            commits: vec![PatchCommitDto {
                hash: None,
                subject: "feat: x".into(),
                author_name: "Ana".into(),
                author_email: "ana@x".into(),
                date: "Mon, 1 Jan 2026 10:00:00 +0100".into(),
                files: vec![PatchFileDto {
                    path: "a.txt".into(),
                    additions: 1,
                    deletions: 0,
                    binary: false,
                }],
            }],
            files: vec![],
            is_mailbox: true,
            applies: false,
            conflicting_files: vec!["a.txt".into()],
            check_message: Some("error: patch failed".into()),
        };
        let json = serde_json::to_value(&preview).unwrap();
        assert_eq!(json["isMailbox"], true);
        assert_eq!(json["conflictingFiles"][0], "a.txt");
        assert_eq!(json["commits"][0]["authorName"], "Ana");
        assert!(json["commits"][0].get("hash").is_none());
        assert_eq!(VcExportPatches::KIND, MessageKind::Command);
        assert_eq!(VcPreviewPatch::KIND, MessageKind::Query);
        assert_eq!(PickPatchFiles::TYPE, "shell.pickPatchFiles");
        assert_eq!(
            serde_json::to_value(RepoOperation::Am).unwrap(),
            serde_json::json!("am")
        );
    }

    #[test]
    fn f_39_set_git_config_nunca_muestra_el_valor_en_debug() {
        let msg: SetGitConfig = serde_json::from_str(
            r#"{"scope":"local","repo":"/r","key":"github.token","value":"ghp_secreto"}"#,
        )
        .unwrap();
        assert_eq!(msg.scope, GitConfigScope::Local);
        let debug = format!("{msg:?}");
        assert!(!debug.contains("ghp_secreto"));
        assert!(debug.contains("github.token"));
        assert_eq!(SetGitConfig::KIND, MessageKind::Command);
        assert_eq!(GitConfig::KIND, MessageKind::Query);
    }

    #[test]
    fn f_39_configuracion_serializa_en_camel_case() {
        let entry = GitConfigEntryDto {
            key: "pull.rebase".into(),
            value: "true".into(),
            origin: "/home/ana/.gitconfig".into(),
            scope: GitConfigScope::Global,
            read_only: true,
            ..GitConfigEntryDto::default()
        };
        let json = serde_json::to_value(&entry).unwrap();
        assert_eq!(json["scope"], "global");
        assert_eq!(json["readOnly"], true);
        let q: GitConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(q.repo, None);
        let open: OpenDiffTool =
            serde_json::from_str(r#"{"repo":"/r","path":"a.rs","staged":true}"#).unwrap();
        assert!(open.staged);
        assert_eq!(open.commit, None);
        let tools = ExternalToolsDto::default();
        assert!(
            serde_json::to_value(tools)
                .unwrap()
                .get("diffTool")
                .is_none()
        );
    }

    #[test]
    fn f_40_sparse_y_clonado_parcial_serializan_en_camel_case() {
        let clone: CloneRepository =
            serde_json::from_str(r#"{"url":"u","parentDir":"/p","directoryName":"d"}"#).unwrap();
        assert!(clone.filter.is_none() && clone.sparse.is_none());
        let json = serde_json::to_value(&clone).unwrap();
        assert!(json.get("filter").is_none() && json.get("sparse").is_none());
        let clone: CloneRepository = serde_json::from_str(
            r#"{"url":"u","parentDir":"/p","directoryName":"d","filter":"tree-zero","sparse":["apps/web"]}"#,
        )
        .unwrap();
        assert_eq!(clone.filter, Some(PartialCloneFilterDto::TreeZero));
        assert_eq!(clone.filter.unwrap().git_spec(), "tree:0");
        assert_eq!(PartialCloneFilterDto::BlobNone.git_spec(), "blob:none");
        assert_eq!(clone.sparse, Some(vec!["apps/web".to_string()]));
        let dto = SparseCheckoutDto {
            mode: CheckoutModeDto::PartialSparse,
            sparse: true,
            cone: true,
            partial_filter: Some("blob:none".into()),
            partial_remote: Some("origin".into()),
            paths: vec!["apps".into()],
            top_level: vec!["apps".into(), "libs".into()],
        };
        let json = serde_json::to_value(&dto).unwrap();
        assert_eq!(json["mode"], "partial-sparse");
        assert_eq!(json["partialFilter"], "blob:none");
        assert_eq!(json["topLevel"][1], "libs");
        let preview: SparsePreviewDto = serde_json::from_str("{}").unwrap();
        assert!(preview.at_risk.is_empty());
        let set: SetSparsePaths = serde_json::from_str(r#"{"repo":"/r","paths":[]}"#).unwrap();
        assert!(!set.confirmed);
        let q: VcSparsePreview = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert!(q.paths.is_none());
    }

    #[test]
    fn f_41_mejoras_con_ia_serializan_en_camel_case() {
        let q: AnalyzeImprovements = serde_json::from_str(
            r#"{"repo":"/r","target":{"kind":"range","base":"main","head":"x","pr":7},"detectAi":true}"#,
        )
        .unwrap();
        assert!(q.detect_ai);
        assert_eq!(
            q.target,
            ImprovementTargetDto::Range(ReviewTargetDto {
                base: "main".into(),
                head: "x".into(),
                pr: Some(7),
            })
        );
        let c = serde_json::to_value(ImprovementTargetDto::Commit { hash: "abc".into() }).unwrap();
        assert_eq!(c, serde_json::json!({"kind":"commit","hash":"abc"}));
        let finding = ImprovementFindingDto {
            id: "f1".into(),
            category: ImprovementCategoryDto::Simplification,
            severity: ImprovementSeverityDto::Nit,
            path: "a.rs".into(),
            start_line: 1,
            end_line: 2,
            message: "m".into(),
            suggested_diff: None,
            basis: FindingBasisDto::Evidence,
        };
        let json = serde_json::to_value(&finding).unwrap();
        assert_eq!(json["startLine"], 1);
        assert_eq!(json["category"], "simplification");
        assert_eq!(json["basis"], "evidence");
        assert!(json.get("suggestedDiff").is_none());
        assert!(ImprovementSeverityDto::Important < ImprovementSeverityDto::Nit);
        assert!(AiLikelihoodDto::High > AiLikelihoodDto::Medium);
        assert_eq!(AnalyzeImprovements::KIND, MessageKind::Query);
        assert_eq!(ApplySuggestedPatch::KIND, MessageKind::Command);
        assert_eq!(CheckSuggestedPatch::TYPE, "review.patch.check");
    }

    #[test]
    fn i392_chat_con_intencion_y_hallazgos() {
        let chat: Chat = serde_json::from_value(serde_json::json!({
            "repo": "/r",
            "messages": [{"role": "user", "content": "Explica el commit `abc1234`"}],
            "intent": {"type": "explainCommit", "hash": "abc1234"}
        }))
        .unwrap();
        assert_eq!(
            chat.intent,
            Some(ChatIntentDto::ExplainCommit {
                hash: "abc1234".into()
            })
        );
        // Sin intención (clientes y conversaciones anteriores) sigue siendo válido.
        let old: Chat =
            serde_json::from_value(serde_json::json!({"messages": [], "attachments": []})).unwrap();
        assert_eq!(old.intent, None);
        let msg: ChatMessageDto =
            serde_json::from_value(serde_json::json!({"role": "assistant", "content": "x"}))
                .unwrap();
        assert!(msg.findings.is_empty());

        let finding = FindingDto {
            kind: FindingKindDto::Risk,
            title: "t".into(),
            detail: "d".into(),
            file: Some("src/a.rs".into()),
            line: Some(3),
        };
        let json = serde_json::to_value(&finding).unwrap();
        assert_eq!(json["kind"], "risk");
        assert_eq!(json["line"], 3);
        let reply = ChatReplyDto {
            text: "hola".into(),
            model: "m".into(),
            findings: Vec::new(),
        };
        assert!(
            serde_json::to_value(&reply)
                .unwrap()
                .get("findings")
                .is_none()
        );
    }

    #[test]
    fn f_43_herramientas_de_terceros_en_camel_case() {
        let dto = ThirdPartyToolDto {
            id: ThirdPartyToolId::Engram,
            name: "Engram".into(),
            purpose: "Memoria".into(),
            required: false,
            installed: false,
            version: None,
            path: None,
            docs_url: "https://example.com".into(),
            install_methods: vec![InstallMethodDto {
                id: "brew".into(),
                label: "Homebrew".into(),
                command: "brew install x".into(),
                automatic: true,
            }],
        };
        let json = serde_json::to_string(&dto).unwrap();
        assert!(json.contains(r#""id":"engram""#));
        assert!(json.contains(r#""docsUrl":"https://example.com""#));
        assert!(json.contains(r#""installMethods":[{"#));
        assert!(!json.contains("version"));
        let install: InstallThirdPartyTool =
            serde_json::from_str(r#"{"tool":"gh","method":"brew"}"#).unwrap();
        assert_eq!(install.tool, ThirdPartyToolId::Gh);
        assert_eq!(InstallThirdPartyTool::KIND, MessageKind::Command);
        assert_eq!(ThirdPartyTools::KIND, MessageKind::Query);
    }

    #[test]
    fn f_44_observaciones_de_engram_con_valores_por_defecto() {
        let query: EngramObservations = serde_json::from_str("{}").unwrap();
        assert!(!query.all_projects);
        assert_eq!(query.limit, 0);
        let query: EngramObservations =
            serde_json::from_str(r#"{"repo":"/r","allProjects":true,"query":"x","limit":5}"#)
                .unwrap();
        assert!(query.all_projects);
        assert_eq!(query.repo.as_deref(), Some("/r"));
        let dto = EngramObservationDto {
            id: 7,
            kind: "decision".into(),
            topic_key: Some("a/b".into()),
            revision_count: 2,
            ..Default::default()
        };
        let json = serde_json::to_string(&dto).unwrap();
        assert!(json.contains(r#""topicKey":"a/b""#));
        assert!(json.contains(r#""revisionCount":2"#));
        assert_eq!(EngramStart::KIND, MessageKind::Command);
    }

    /// Auditoría #414: probar la conexión no cambia estado, así que es una Query
    /// (como `TestSshConnection`).
    #[test]
    fn audit_2_probar_la_conexion_de_ia_es_una_query() {
        assert_eq!(TestConnection::KIND, MessageKind::Query);
        assert_eq!(TestConnection::TYPE, "assistant.testConnection");
    }

    #[test]
    fn audit_5_reset_lleva_el_head_esperado_opcional() {
        let r: Reset =
            serde_json::from_str(r#"{"repo":"/r","target":"HEAD~1","kind":"hard"}"#).unwrap();
        assert_eq!(r.expected_head, None);
        let json = serde_json::to_string(&Reset {
            expected_head: Some("abc".into()),
            ..r
        })
        .unwrap();
        assert!(json.contains(r#""expectedHead":"abc""#), "{json}");
    }

    /// Auditoría #414 / ADR-0014: commands migrados que ya no devuelven read models; la UI
    /// relee con la query existente.
    #[test]
    fn audit_1_commands_migrados_devuelven_id_o_nada() {
        fn command_returns<M: Message<Output = O>, O>() {
            assert_eq!(M::KIND, MessageKind::Command, "{}", M::TYPE);
        }
        command_returns::<SaveProjectGroup, String>();
        command_returns::<SaveChatPrompt, String>();
        command_returns::<SetGlobalProfile, ()>();
    }
}
