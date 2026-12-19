//! Submódulos (F-26).

use serde::{Deserialize, Serialize};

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

#[cfg(test)]
mod tests {
    use crate::*;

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
}
