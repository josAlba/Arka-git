//! Shell: mensajes que resuelve la app (terminal, diálogos, ventanas).

use serde::{Deserialize, Serialize};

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

/// #392: pantalla completa de la ventana del asistente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistantWindowFullscreen {
    pub repo: String,
    pub fullscreen: bool,
}
message!(
    AssistantWindowFullscreen,
    "shell.assistantFullscreen",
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

/// F-36.2: diálogo nativo para elegir parches (solo la app). Vacío si se cancela.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickPatchFiles {
    #[serde(default)]
    pub title: Option<String>,
}
message!(PickPatchFiles, "shell.pickPatchFiles", Query, Vec<String>);

#[cfg(test)]
mod tests {
    use crate::*;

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
            r#"{"theme":"dark","syntaxTheme":"follow","language":"es","gitPath":"git","ghPath":"gh","pullMode":"merge","worktreesBaseDir":null,"autoRefreshMinutes":10,"autoFetchMinutes":5,"gravatarEnabled":true,"graphColumns":{"graphWidth":0,"authorWidth":120,"dateWidth":96,"hashWidth":60,"refsWidth":170,"showGraph":true,"authorMode":"avatarName","showDate":true,"relativeDate":true,"showHash":true,"showRefs":true,"showBadges":true,"graphScale":100},"graphFocus":{"layout":"metro","focus":"dimmed","labels":"full","avatars":true,"minimap":true},"notificationsEnabled":true,"signatureBadges":true,"checkUpdatesOnStart":true,"closeBehavior":"background","launchAtLogin":false}"#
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
    fn i392_pantalla_completa_del_asistente_es_un_command() {
        assert_eq!(AssistantWindowFullscreen::KIND, MessageKind::Command);
        assert_eq!(AssistantWindowFullscreen::TYPE, "shell.assistantFullscreen");
        let msg: AssistantWindowFullscreen =
            serde_json::from_str(r#"{"repo":"/r","fullscreen":true}"#).unwrap();
        assert!(msg.fullscreen);
        assert_eq!(msg.repo, "/r");
    }
}
