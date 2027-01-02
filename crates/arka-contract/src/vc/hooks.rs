//! Hooks de git (F-29).

use serde::{Deserialize, Serialize};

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
    /// La carpeta efectiva no existe (p. ej. `core.hooksPath` apunta a una que no está en esta rama).
    #[serde(default)]
    pub dir_missing: bool,
    /// Archivos de la carpeta cuyo nombre no reconoce git (`pre-commit.sh`…): no se ejecutan.
    #[serde(default)]
    pub unrecognized: Vec<String>,
    /// Hooks activos de `.git/hooks` que git ignora porque `core.hooksPath` apunta a otra carpeta.
    #[serde(default)]
    pub shadowed: Vec<String>,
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

#[cfg(test)]
mod tests {
    use crate::*;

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
}
