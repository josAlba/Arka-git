//! Ajustes de la aplicación.

use crate::kernel::default_true;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
    System,
}

/// F-33.9 (#394): tema de resaltado de sintaxis elegido por el usuario.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SyntaxTheme {
    /// Sigue el tema de la app: GitHub Dark con tema oscuro y GitHub Light con tema claro.
    #[default]
    Follow,
    GithubLight,
    GithubDark,
    Monokai,
    OneDark,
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
    /// F-33.9 (#394): tema del resaltado de sintaxis; por defecto sigue al de la app.
    #[serde(default)]
    pub syntax_theme: SyntaxTheme,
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
            syntax_theme: SyntaxTheme::Follow,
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
    /// F-33.9 (#394): tema del resaltado de sintaxis; si falta, se conserva el guardado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub syntax_theme: Option<SyntaxTheme>,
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

#[cfg(test)]
mod tests {
    use crate::*;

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
    fn f_33_9_el_tema_de_sintaxis_por_defecto_sigue_al_de_la_app_y_es_compatible() {
        assert_eq!(AppSettingsDto::default().syntax_theme, SyntaxTheme::Follow);
        let legacy: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert_eq!(legacy.syntax_theme, SyntaxTheme::Follow);
        let json = serde_json::to_value(AppSettingsDto::default()).unwrap();
        assert_eq!(json["syntaxTheme"], serde_json::json!("follow"));
        let patch: SettingsPatch = serde_json::from_str(r#"{"syntaxTheme":"monokai"}"#).unwrap();
        assert_eq!(patch.syntax_theme, Some(SyntaxTheme::Monokai));
        assert_eq!(
            serde_json::to_string(&SyntaxTheme::GithubDark).unwrap(),
            r#""githubDark""#
        );
        assert_eq!(
            serde_json::to_string(&SyntaxTheme::OneDark).unwrap(),
            r#""oneDark""#
        );
    }
}
